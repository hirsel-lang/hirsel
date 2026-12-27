// The frozen point clouds and queries of hirsel/main.hirsel, searched with nanoflann.
//   inputs CLOUD     every coordinate and then every query, as little-endian f64
//   answers CLOUD    every ranked answer from the tree: a count, then each id and distance
//   measured CLOUD   the same answers from measuring every point, without a tree
//   time CLOUD SEARCH PASSES [CTL ACK]   passes over the queries after one that warms up
#define NANOFLANN_FIRST_MATCH
#include <algorithm>
#include <array>
#include <chrono>
#include <cmath>
#include <cstdint>
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <limits>
#include <string>
#include <vector>

#include <fcntl.h>
#include <unistd.h>

#include "nanoflann.hpp"

using Point = std::array<double, 3>;
using Item  = nanoflann::ResultItem<uint32_t, double>;

constexpr size_t QUERIES = 4096;

struct Cloud
{
    int                   axes;
    size_t                count;
    std::array<double, 2> radii;
};

const Cloud CLOUDS[] = {
    {2, 1024, {0.0025, 0.02}},           {2, 16384, {0.00015625, 0.00125}},
    {2, 262144, {0.000009765625, 0.000078125}}, {3, 1024, {0.015625, 0.0625}},
    {3, 16384, {0.0025, 0.01}},          {3, 262144, {0.0004, 0.0016}},
};
const size_t NEAREST[] = {1, 4, 16, 64};

uint64_t next(uint64_t& state)
{
    uint64_t z = state += 0x9e3779b97f4a7c15;
    z          = (z ^ z >> 30) * 0xbf58476d1ce4e5b9;
    z          = (z ^ z >> 27) * 0x94d049bb133111eb;
    return z ^ z >> 31;
}

double unit(uint64_t& state) { return double(next(state) >> 11) * 0x1p-53; }
double snap(double v) { return std::floor(v * 64) / 64; }

struct Input
{
    std::vector<Point> points, queries;

    explicit Input(const Cloud& cloud)
    {
        const double edges[] = {0.0, -0.0, 1.0, 0x1.fffffffffffffp-1};
        uint64_t     state   = 0xa5a5a5a5;
        for (size_t i = 0; i < cloud.count; i++)
        {
            Point p{};
            for (int a = 0; a < cloud.axes; a++) p[a] = unit(state);
            if (i % 16 == 7)
                p = points[next(state) % i];
            else if (i % 16 == 11)
                p = {snap(p[0]), snap(p[1]), snap(p[2])};
            else if (i % 16 == 13)
            {
                const uint64_t r    = next(state);
                p[r % cloud.axes] = edges[(r >> 8) % 4];
            }
            points.push_back(p);
        }
        for (size_t i = 0; i < QUERIES; i++)
        {
            Point p{};
            for (int a = 0; a < cloud.axes; a++)
            {
                const double v = unit(state);
                p[a]           = i % 4 == 1 ? snap(v) : v * 1.25 - 0.125;
            }
            if (i % 4 == 0) p = points[next(state) % cloud.count];
            queries.push_back(p);
        }
        std::stable_sort(queries.begin(), queries.end());
    }

    size_t kdtree_get_point_count() const { return points.size(); }
    double kdtree_get_pt(size_t i, size_t axis) const { return points[i][axis]; }
    template <class Box>
    bool kdtree_get_bbox(Box&) const
    {
        return false;
    }
};

// Ranks by distance and then id. nanoflann offers a point only when it is nearer than
// `worstDist`, so that is one step past the last distance: a lower id at it still counts.
class Ranked
{
   public:
    using DistanceType = double;
    using IndexType    = uint32_t;
    using CountType    = size_t;

    Ranked(size_t capacity, uint32_t* ids, double* distances)
        : ids_(ids), distances_(distances), capacity_(capacity)
    {
    }
    size_t size() const { return count_; }
    bool   empty() const { return count_ == 0; }
    bool   full() const { return count_ == capacity_; }
    double worstDist() const { return worst_; }
    void   sort() {}
    bool   addPoint(double distance, uint32_t id)
    {
        nanoflann::detail::addPointToSortedResultSet(
            distances_, ids_, count_, capacity_, distance, id);
        if (full())
            worst_ = std::nextafter(
                distances_[capacity_ - 1], std::numeric_limits<double>::infinity());
        return true;
    }

   private:
    uint32_t* ids_;
    double*   distances_;
    size_t    capacity_;
    size_t    count_ = 0;
    double    worst_ = std::numeric_limits<double>::infinity();
};

void put(uint64_t v) { fwrite(&v, 8, 1, stdout); }
void put(double v) { fwrite(&v, 8, 1, stdout); }

void put(const std::vector<Item>& items, size_t count)
{
    put(uint64_t(count));
    for (size_t i = 0; i < count; i++)
    {
        put(uint64_t(items[i].first));
        put(items[i].second);
    }
}

void measured(const Cloud& cloud)
{
    const Input                    input(cloud);
    std::vector<std::vector<Item>> ranked;
    for (const Point& q : input.queries)
    {
        std::vector<Item> all;
        for (size_t i = 0; i < cloud.count; i++)
        {
            const Point& p = input.points[i];
            const double x = p[0] - q[0], y = p[1] - q[1], z = p[2] - q[2];
            double       d = x * x + y * y;
            if (cloud.axes == 3) d += z * z;
            all.emplace_back(uint32_t(i), d);
        }
        const auto before = [](const Item& a, const Item& b)
        { return a.second != b.second ? a.second < b.second : a.first < b.first; };
        const size_t inside = std::count_if(
            all.begin(), all.end(), [&](const Item& i) { return i.second < cloud.radii[1]; });
        const size_t kept = std::max<size_t>(inside, 64);
        std::partial_sort(all.begin(), all.begin() + kept, all.end(), before);
        all.resize(kept);
        ranked.push_back(std::move(all));
    }
    for (size_t k : NEAREST)
        for (const auto& all : ranked) put(all, k);
    for (double radius : cloud.radii)
        for (const auto& all : ranked)
            put(all, std::count_if(
                         all.begin(), all.end(), [&](const Item& i) { return i.second < radius; }));
}

void count(const char* ctl, const char* ack, const char* command)
{
    char          got[5];
    const int     out = open(ctl, O_WRONLY), in = open(ack, O_RDONLY);
    const ssize_t size = strlen(command);
    if (out < 0 || in < 0 || write(out, command, size) != size) abort();
    for (ssize_t at = 0, n; at < 5; at += n)
        if ((n = read(in, got + at, 5 - at)) <= 0) abort();
    if (memcmp(got, "ack\n", 5)) abort();
    close(out);
    close(in);
}

template <int AXES>
void run(const Cloud& cloud, int argc, char** argv)
{
    using Tree = nanoflann::KDTreeSingleIndexAdaptor<
        nanoflann::L2_Simple_Adaptor<double, Input, double, uint32_t>, Input, AXES, uint32_t>;
    using Time = std::chrono::steady_clock;
    const Input input(cloud);

    const Tree tree(AXES, input);

    uint32_t          ids[64];
    double            distances[64];
    std::vector<Item> inside;
    inside.reserve(cloud.count);
    const nanoflann::SearchParameters unsorted(0, false);

    if (!strcmp(argv[1], "answers"))
    {
        for (size_t k : NEAREST)
            for (const Point& q : input.queries)
            {
                Ranked ranked(k, ids, distances);
                tree.findNeighbors(ranked, q.data());
                put(uint64_t(ranked.size()));
                for (size_t i = 0; i < ranked.size(); i++)
                {
                    put(uint64_t(ids[i]));
                    put(distances[i]);
                }
            }
        for (double radius : cloud.radii)
            for (const Point& q : input.queries)
            {
                const size_t count = tree.radiusSearch(q.data(), radius, inside, unsorted);
                std::sort(
                    inside.begin(), inside.end(), [](const Item& a, const Item& b)
                    { return a.second != b.second ? a.second < b.second : a.first < b.first; });
                put(inside, count);
            }
        return;
    }

    const std::string search = argv[3];
    const int         passes = atoi(argv[4]);
    const bool        counted = argc == 7 && !access(argv[5], F_OK);
    const auto        report  = [&](auto pass)
    {
        const uint64_t expected = pass();
        if (counted) count(argv[5], argv[6], "enable\n");
        const auto start = Time::now();
        for (int i = 0; i < passes; i++)
            if (pass() != expected) abort();
        const long long took = std::chrono::nanoseconds(Time::now() - start).count();
        if (counted) count(argv[5], argv[6], "disable\n");
        printf("{\"queries\":%zu,\"sum\":%llu,\"kernel_ns\":%lld}\n", QUERIES * passes,
               (unsigned long long)expected, took);
    };
    for (size_t k : NEAREST)
        if (search == "nearest-" + std::to_string(k)) report([&]
        {
            uint64_t sum = 0;
            for (const Point& q : input.queries)
            {
                Ranked ranked(k, ids, distances);
                tree.findNeighbors(ranked, q.data());
                sum += ids[k - 1];
            }
            return sum;
        });
    for (size_t r = 0; r < 2; r++)
        if (search == "within-" + std::to_string(r)) report([&]
        {
            uint64_t sum = 0;
            for (const Point& q : input.queries)
                sum += tree.radiusSearch(q.data(), cloud.radii[r], inside, unsorted);
            return sum;
        });
}

int main(int argc, char** argv)
{
    const std::string mode = argc > 2 ? argv[1] : "";
    const size_t      at   = argc > 2 ? strtoull(argv[2], 0, 10) : 0;
    if (at >= 6 || (mode == "time" ? argc != 5 && argc != 7 : argc != 3)) return 2;
    const Cloud& cloud = CLOUDS[at];
    if (mode == "measured")
        measured(cloud);
    else if (mode == "inputs")
    {
        const Input input(cloud);
        for (const Point& p : input.points)
            for (double v : p) put(v);
        for (const Point& p : input.queries)
            for (double v : p) put(v);
    }
    else if (mode != "answers" && mode != "time")
        return 2;
    else if (cloud.axes == 2)
        run<2>(cloud, argc, argv);
    else
        run<3>(cloud, argc, argv);
}
