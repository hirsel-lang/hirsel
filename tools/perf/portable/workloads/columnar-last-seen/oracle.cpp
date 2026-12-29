#include "trace.hpp"
#include <list>
#include <map>
#include <random>
#include <set>

using Order = std::list<Word>;
struct Entry {
    Word seen;
    Order::iterator position;
};

static Word event(Op op, Word id, Word stamp = 0) {
    return (stamp << 32) | (op << 16) | id;
}

static void oracle(const Names& names, const std::string& row, const Words& base, const Words& ops) {
    save(row + ".trace", ops);
    std::map<std::string, Entry> ordered;
    Order order;
    auto apply = [&](Word op) -> Word {
        auto i = key(op);
        auto now = tick(op);
        if (kind(op) == scan) {
            Word active = 0;
            for (const auto& [_, e] : ordered)
                if (e.seen <= now && now - e.seen < 300) ++active;
            return active;
        }
        auto it = ordered.find(names.at(i));
        Word previous = it == ordered.end() ? missing : it->second.seen;
        if (kind(op) == put) {
            if (previous == missing) {
                order.push_back(i);
                ordered.emplace(names[i], Entry{now, std::prev(order.end())});
            } else {
                it->second.seen = now;
            }
        } else if (kind(op) == remove_key && it != ordered.end()) {
            order.erase(it->second.position);
            ordered.erase(it);
        }
        return previous;
    };
    for (auto op : base) require(apply(op) == missing, "duplicate initial user");
    Words answers;
    for (auto op : ops) answers.push_back(apply(op));
    Words final, values;
    for (const auto& name : names) {
        auto it = ordered.find(name);
        final.push_back(it == ordered.end() ? missing : it->second.seen);
    }
    for (const auto& [_, e] : ordered) values.push_back(e.seen);
    std::sort(values.begin(), values.end());
    final.insert(final.end(), values.begin(), values.end());
    save(row + ".answers", answers);
    save(row + ".final", final);
    save(row + ".order", Words(order.begin(), order.end()));
    if (row == "replay") require(ordered.size() == users, "distinct names");
    std::cout << row << ' ' << answers.size() << ' ' << ordered.size() << '\n';
}

int main() {
    std::mt19937 rng(510029);
    Names names;
    std::ofstream out("names.txt");
    Words base, replay, scans, lookup, update, churn;
    for (Word i = 0; i < users * 2; ++i) {
        names.push_back("team/" + std::to_string(i % 41) + "/member/" + std::to_string(i));
        out << names.back() << '\n';
        if (i < users) base.push_back(event(put, i, 3200 + rng() % 400));
    }
    require(std::set<std::string>(names.begin(), names.end()).size() == names.size(), "names");
    save("base.trace", base);

    constexpr Word writes = 137019;
    Word distinct = 0, done = 0;
    for (Word t = 0; t < 3600; ++t) {
        while (done < (t + 1) * writes / 3600) {
            auto id = distinct < (t + 1) * users / 3600 ? distinct++ : rng() % distinct;
            replay.push_back(event(put, id, t));
            ++done;
        }
        if (t) {
            replay.push_back(event(scan, 0, t));
            scans.push_back(event(scan, 0, 3599 + rng() % 301));
        }
    }
    require(distinct == users && done == writes && replay.size() == writes + 3599, "hour");
    for (Word i = 0; i < 524288; ++i) {
        lookup.push_back(event(get, rng() % users + (i % 8 ? 0 : users)));
        update.push_back(event(put, rng() % users, 3600 + i / 40));
    }
    Words live;
    for (Word i = 0; i < users; ++i) live.push_back(i);
    for (Word i = 0; i < 131072; ++i) {
        auto& current = live[rng() % users];
        churn.push_back(event(remove_key, current));
        if (i % 16 == 0) churn.push_back(event(remove_key, current));
        current = (current + users) % (2 * users);
        churn.push_back(event(put, current, 3600 + i / 40));
        if (i % 4096 == 0) churn.push_back(event(scan, 0, 3600 + i / 40));
    }
    oracle(names, "empty", {}, {});
    oracle(names, "boundary", {}, {event(scan, 0, 0), event(get, 0), event(remove_key, 0),
        event(put, 0, 0), event(put, 1, 0), event(put, 1, 1), event(scan, 0, 299),
        event(scan, 0, 300), event(scan, 0, 301), event(remove_key, 0), event(put, 0, 301)});
    oracle(names, "replay", {}, replay);
    oracle(names, "scans", base, scans);
    oracle(names, "lookup", base, lookup);
    oracle(names, "update", base, update);
    oracle(names, "churn", base, churn);
}
