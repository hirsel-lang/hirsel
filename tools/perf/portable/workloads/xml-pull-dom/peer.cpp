// pugixml driver for xml-pull-dom.
//
//   peer dom ARCHIVE ROUNDS [--perf-fifo CTL ACK]     load_buffer and teardown
//   peer write ARCHIVE ROUNDS [--perf-fifo CTL ACK]   serialization of loaded documents
//   peer events ARCHIVE OUT                           every node in document order
//   peer text ARCHIVE OUT                             every document as written by `write`
//   peer canonical ARCHIVE OUT                        James Clark's canonical form
//   peer refuse ARCHIVE                               every document must fail to load
#include <algorithm>
#include <cinttypes>
#include <cstdint>
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <ctime>
#include <string>
#include <string_view>
#include <vector>

#include "pugixml.hpp"

namespace {

// The information hirsel.ai/xml keeps: all text, comments and instructions, no declaration.
constexpr unsigned PARSE =
    pugi::parse_default | pugi::parse_comments | pugi::parse_pi | pugi::parse_ws_pcdata;
constexpr unsigned WRITE =
    pugi::format_raw | pugi::format_no_declaration | pugi::format_no_empty_element_tags;

[[noreturn]] void die(const char* why) {
  std::fprintf(stderr, "peer: %s\n", why);
  std::exit(1);
}

uint64_t now_ns() {
  timespec ts;
  if (clock_gettime(CLOCK_MONOTONIC, &ts) != 0) die("clock_gettime");
  return uint64_t(ts.tv_sec) * 1000000000 + uint64_t(ts.tv_nsec);
}

uint64_t fnv64(std::string_view data) {
  uint64_t h = 0xcbf29ce484222325;
  for (unsigned char byte : data) h = (h ^ byte) * 0x100000001b3;
  return h;
}

std::vector<std::string> read_archive(const char* path) {
  FILE* f = std::fopen(path, "rb");
  uint64_t count;
  if (!f || std::fread(&count, 8, 1, f) != 1 || count > 4096) die(path);
  std::vector<uint64_t> sizes(count);
  if (std::fread(sizes.data(), 8, count, f) != count) die(path);
  std::vector<std::string> docs;
  for (uint64_t size : sizes) {
    docs.emplace_back(size, '\0');
    if (std::fread(docs.back().data(), 1, size, f) != size) die(path);
  }
  if (std::fgetc(f) != EOF) die(path);
  std::fclose(f);
  return docs;
}

void save(const char* path, const std::string& data) {
  FILE* f = std::fopen(path, "wb");
  if (!f || std::fwrite(data.data(), 1, data.size(), f) != data.size() || std::fclose(f) != 0)
    die(path);
}

struct Fifo {
  const char* ctl = nullptr;
  const char* ack = nullptr;

  Fifo(int argc, char** argv, int at) {
    if (at + 2 < argc && std::strcmp(argv[at], "--perf-fifo") == 0) {
      ctl = argv[at + 1];
      ack = argv[at + 2];
      FILE* f = std::fopen(ctl, "r+b");
      if (!f) {
        ctl = nullptr;
        return;
      }
      std::fclose(f);
    }
  }

  void send(const char* command) const {
    if (!ctl) return;
    FILE* f = std::fopen(ctl, "wb");
    if (!f || std::fputs(command, f) < 0 || std::fclose(f) != 0) die("perf.ctl");
    char reply[5];
    f = std::fopen(ack, "rb");
    if (!f || std::fread(reply, 1, 5, f) != 5 || std::memcmp(reply, "ack\n\0", 5) != 0)
      die("perf.ack");
    std::fclose(f);
  }
};

struct Sink : pugi::xml_writer {
  std::string data;
  void write(const void* bytes, size_t size) override {
    data.append(static_cast<const char*>(bytes), size);
  }
};

void load(pugi::xml_document& doc, const std::string& source) {
  if (!doc.load_buffer(source.data(), source.size(), PARSE)) die("a document was refused");
}

void field(std::string& out, const char* text) {
  out += text;
  out += '\0';
}

// The same events the pull reader gives, in the same bytes. Returns the number of nodes.
uint64_t events(std::string& out, pugi::xml_node parent) {
  uint64_t count = 0;
  for (pugi::xml_node node : parent.children()) {
    count++;
    switch (node.type()) {
      case pugi::node_element:
        out += 'S';
        field(out, node.name());
        for (pugi::xml_attribute a : node.attributes()) {
          field(out, a.name());
          field(out, a.value());
        }
        out += '\1';
        count += events(out, node);
        out += 'E';
        field(out, node.name());
        break;
      case pugi::node_pcdata:
      case pugi::node_cdata:
        out += 'T';
        field(out, node.value());
        break;
      case pugi::node_comment:
        out += 'C';
        field(out, node.value());
        break;
      case pugi::node_pi:
        out += 'P';
        field(out, node.name());
        field(out, node.value());
        break;
      default:
        die("unexpected node");
    }
  }
  return count;
}

// hirsel.ai/xml keeps the characters of a CDATA section and writes them escaped.
void plain_text(pugi::xml_node parent) {
  for (pugi::xml_node node = parent.first_child(); node; node = node.next_sibling()) {
    if (node.type() == pugi::node_cdata) {
      pugi::xml_node text = parent.insert_child_before(pugi::node_pcdata, node);
      text.set_value(node.value());
      parent.remove_child(node);
      node = text;
    } else {
      plain_text(node);
    }
  }
}

void escaped(std::string& out, const char* text) {
  for (; *text; text++) {
    switch (*text) {
      case '&': out += "&amp;"; break;
      case '<': out += "&lt;"; break;
      case '>': out += "&gt;"; break;
      case '"': out += "&quot;"; break;
      case '\t': out += "&#9;"; break;
      case '\n': out += "&#10;"; break;
      case '\r': out += "&#13;"; break;
      default: out += *text;
    }
  }
}

// Written from the canonical form's grammar, not with pugixml's writer.
void canonical(std::string& out, pugi::xml_node parent) {
  for (pugi::xml_node node : parent.children()) {
    if (node.type() == pugi::node_element) {
      std::vector<std::pair<std::string_view, const char*>> attributes;
      for (pugi::xml_attribute a : node.attributes()) attributes.emplace_back(a.name(), a.value());
      std::sort(attributes.begin(), attributes.end(),
                [](auto& a, auto& b) { return a.first < b.first; });
      (out += '<') += node.name();
      for (auto& [name, value] : attributes) {
        ((out += ' ') += name) += "=\"";
        escaped(out, value);
        out += '"';
      }
      out += '>';
      canonical(out, node);
      ((out += "</") += node.name()) += '>';
    } else if (node.type() == pugi::node_pi) {
      (((out += "<?") += node.name()) += ' ') += node.value();
      out += "?>";
    } else if (node.type() != pugi::node_comment) {
      escaped(out, node.value());
    }
  }
}

void report(uint64_t rounds, uint64_t bytes, uint64_t nodes, uint64_t digest, uint64_t ns) {
  std::printf("{\"rounds\":%" PRIu64 ",\"bytes\":%" PRIu64 ",\"nodes\":%" PRIu64
              ",\"digest\":\"%016" PRIx64 "\",\"kernel_ns\":%" PRIu64 "}\n",
              rounds, bytes, nodes, digest, ns);
}

}  // namespace

int main(int argc, char** argv) {
  if (argc < 3) die("usage: peer dom|write|events|text|canonical|refuse ARCHIVE ...");
  const std::string_view mode = argv[1];
  const std::vector<std::string> docs = read_archive(argv[2]);
  if (mode == "refuse") {
    for (size_t i = 0; i < docs.size(); i++) {
      pugi::xml_document doc;
      if (doc.load_buffer(docs[i].data(), docs[i].size(), PARSE)) {
        std::fprintf(stderr, "peer: document %zu was accepted\n", i);
        return 1;
      }
    }
    return 0;
  }
  if (argc < 4) die("missing argument");
  if (mode == "events" || mode == "canonical" || mode == "text") {
    std::string out;
    Sink sink;
    for (const std::string& source : docs) {
      pugi::xml_document doc;
      load(doc, source);
      if (mode == "events") {
        events(out, doc);
      } else if (mode == "canonical") {
        canonical(out, doc);
      } else {
        plain_text(doc);
        doc.save(sink, "", WRITE, pugi::encoding_utf8);
      }
    }
    save(argv[3], mode == "text" ? sink.data : out);
    return 0;
  }
  const uint64_t rounds = std::strtoull(argv[3], nullptr, 10);
  const Fifo fifo(argc, argv, 4);
  uint64_t bytes = 0, nodes = 0;
  if (mode == "dom") {
    uint64_t roots = 0;
    fifo.send("enable\n");
    const uint64_t begin = now_ns();
    for (uint64_t round = 0; round < rounds; round++) {
      for (const std::string& source : docs) {
        pugi::xml_document doc;
        load(doc, source);
        roots += bool(doc.document_element());
        bytes += source.size();
      }
    }
    const uint64_t ns = now_ns() - begin;
    fifo.send("disable\n");
    if (roots != rounds * docs.size()) die("a document has no root");
    std::string out;
    for (const std::string& source : docs) {
      pugi::xml_document doc;
      load(doc, source);
      nodes += events(out, doc);
    }
    report(rounds, bytes, nodes, fnv64(out), ns);
    return 0;
  }
  if (mode == "write") {
    std::vector<pugi::xml_document> loaded(docs.size());
    std::string scratch, all;
    for (size_t i = 0; i < docs.size(); i++) {
      load(loaded[i], docs[i]);
      plain_text(loaded[i]);
      nodes += events(scratch, loaded[i]);
      Sink sink;
      loaded[i].save(sink, "", WRITE, pugi::encoding_utf8);
      all += sink.data;
    }
    fifo.send("enable\n");
    const uint64_t begin = now_ns();
    for (uint64_t round = 0; round < rounds; round++) {
      for (const pugi::xml_document& doc : loaded) {
        Sink sink;
        doc.save(sink, "", WRITE, pugi::encoding_utf8);
        bytes += sink.data.size();
      }
    }
    const uint64_t ns = now_ns() - begin;
    fifo.send("disable\n");
    report(rounds, bytes, nodes, fnv64(all), ns);
    return 0;
  }
  die("unknown mode");
}
