#include <ATen/ATen.h>
#include <ATen/Parallel.h>
#include <torch/optim/adamw.h>
#include "window.h"

using at::Tensor;
using torch::optim::AdamW;
using torch::optim::AdamWOptions;
using torch::optim::AdamWParamState;

// The wheel supplies the CPU operators, autograd and optimizer. Use the same
// serialized inputs and snapshot order as the other drivers.
int main(int argc, char **argv) {
    if (argc < 7) return 2;
    std::string row = argv[1];
    bool small = !strcmp(argv[2], "cand");
    int iters = atoi(argv[3]), threads = atoi(argv[6]);
    at::set_num_threads(threads);
    if (at::get_num_threads() != threads) return 2;
    fprintf(stderr, "PyTorch CPU %s threads=%d\n", at::get_cpu_capability().c_str(), threads);
    int b = small ? 7 : 16, m = small ? 33 : 128, k = small ? 65 : 128;
    int n = small ? 17 : 64, ov = small ? 40 : 80, batch = small ? 32 : 128;
    bool reduce = row.starts_with("reduce_"), train = row == "train_step";
    bool backward = !reduce || row.ends_with("_bwd");
    bool contig = row == "bmm_contig", shared = row == "bmm_bcast";
    bool trans = row.find("_transposed_") != std::string::npos;
    bool stride = row.find("_strided_") != std::string::npos;
    bool expand = row.find("_broadcast_") != std::string::npos;
    int axis = row.starts_with("reduce_first_") ? 0 : row.starts_with("reduce_last_") ? 2 : -1;
    std::vector<Tensor> params;
    Tensor x, w, bias, g, a, c, labels, loss, y;
    std::unique_ptr<AdamW> opt;
    auto read = [&](const char *name, const char *size, int count) {
        return at::from_blob(load(argv[4], name, size, count), {count}, free, at::kFloat);
    };
    Tensor raw;
    int pos = 0;
    auto input = [&](at::IntArrayRef shape, bool grad = true) {
        int count = 1;
        for (auto v : shape) count *= v;
        Tensor t = raw.narrow(0, pos, count).view(shape);
        pos += count;
        if (grad) params.push_back(t.set_requires_grad(true));
        return t;
    };
    if (train) {
        auto digits = read("train", "digits", 320*794);
        x = digits.narrow(0, 0, batch*784).view({batch,1,28,28});
        labels = digits.narrow(0, 320*784, batch*10).view({batch,10}).argmax(1);
        raw = read("train", "weights", 13610);
        input({8,1,3,3}); input({8}); input({1352,10}); input({10});
        opt = std::make_unique<AdamW>(params, AdamWOptions(1e-3).weight_decay(0.01));
    } else if (reduce) {
        int base = expand ? 1 : b;
        raw = read("reduce", argv[2], base*m*2*k);
        x = input({base,m,2*k}, backward);
    } else if (row == "strided_view_bwd") {
        raw = read(argv[1], argv[2], b*m*(3*k+2*ov));
        x = input({b,m,2*k});
        w = input({b,k,m}, false);
        a = input({b,m,ov}, false);
        c = input({b,m,ov}, false);
    } else if (row == "broadcast_bwd") {
        raw = read(argv[1], argv[2], (b+1)*m*k+k);
        x = input({b,m,k}); w = input({1,m,k}); bias = input({1,1,k});
    } else if (row.starts_with("bmm_")) {
        int ak = contig ? k : 2*k, bb = shared ? 1 : b;
        raw = read(argv[1], argv[2], b*m*ak + bb*k*n + b*m*n);
        x = input({b,m,ak}); w = input({bb,k,n}); g = input({b,m,n}, false);
    } else return 2;
    if (pos != raw.numel()) return 2;

    auto step = [&]() {
        for (auto &p : params) p.mutable_grad() = Tensor();
        if (train) {
            auto h = at::relu(at::conv2d(x, params[0], params[1]));
            auto flat = at::max_pool2d(h, {2,2}, {2,2}).flatten(1);
            y = at::matmul(flat, params[2]) + params[3];
            loss = at::cross_entropy_loss(y, labels);
        } else if (reduce) {
            auto v = trans ? x.transpose(0, 2) : stride ? x.slice(2, 0, 2*k, 2)
                   : expand ? x.expand({b,m,2*k}) : x;
            y = axis < 0 ? v.sum() : v.sum(axis);
            if (!backward) return;
            loss = axis < 0 ? y : y.sum();
        } else if (row == "strided_view_bwd") {
            auto s = x.slice(2, 0, 2*k, 2);
            loss = (s*s+s).sum() + (s.transpose(1,2)*w).sum()
                 + (x.slice(2, 0, 2*ov, 2)*a).sum() + (x.slice(2, ov, 3*ov, 2)*c).sum();
        } else if (row == "broadcast_bwd") {
            auto z = x*w+bias;
            loss = (z*z).sum();
        } else {
            auto lhs = contig ? x : x.slice(2, 0, 2*k, 2);
            loss = (at::matmul(lhs, w)*g).sum();
        }
        loss.backward();
        if (train) opt->step();
    };
    perf_open(argc, argv);
    step();
    toggle("enable\n");
    int64_t start = now_ns();
    for (int i = 0; i < iters; i++) step();
    int64_t elapsed = now_ns() - start;
    toggle("disable\n");
    FILE *f = fopen(argv[5], "wb");
    if (!f) return 2;
    auto emit = [&](Tensor t) { dump(f, t.contiguous().data_ptr<float>(), t.numel()); };
    if (backward) emit(loss);
    if (reduce || train) emit(y);
    for (auto &p : params) emit(p.grad());
    if (train) {
        for (auto &p : params) emit(p);
        for (bool second : {false,true}) {
            for (auto &p : params) {
                auto &state = static_cast<AdamWParamState&>(*opt->state().at(p.unsafeGetTensorImpl()));
                emit(second ? state.exp_avg_sq() : state.exp_avg());
            }
        }
    }
    report(f, argv[1], argv[2], iters, elapsed);
}
