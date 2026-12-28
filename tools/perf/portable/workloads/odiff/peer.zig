const std = @import("std");
const lib = @import("odiff_lib");
const diff = lib.diff;
const image = lib.io;
const alloc = std.heap.smp_allocator;
const Bytes = std.ArrayList(u8);
const c = @cImport({
    @cInclude("stdio.h");
    @cInclude("unistd.h");
});

fn toggle(ctl: [*:0]const u8, ack: [*:0]const u8, cmd: []const u8) !void {
    const f = c.fopen(ctl, "w") orelse return error.Control;
    const n = c.fwrite(cmd.ptr, 1, cmd.len, f);
    if (c.fclose(f) != 0 or n != cmd.len) return error.Control;
    const g = c.fopen(ack, "r") orelse return error.Acknowledge;
    var reply: [5]u8 = undefined;
    const got = c.fread(&reply, 1, 5, g);
    if (c.fclose(g) != 0 or got != 5 or !std.mem.eql(u8, &reply, "ack\n\x00")) return error.Acknowledge;
}

fn now(io: std.Io) u64 {
    return @intCast(std.Io.Timestamp.now(io, .awake).toNanoseconds());
}

fn read(comptime T: type, src: *[]u8) T {
    const val = std.mem.readInt(T, src.*[0..@sizeOf(T)], .little);
    src.* = src.*[@sizeOf(T)..];
    return val;
}

fn raster(src: *[]u8, w: u32, h: u32) image.Image {
    const pixels: [*]u32 = @ptrCast(@alignCast(src.*.ptr));
    src.* = src.*[w * h * 4 ..];
    return .{ .width = w, .height = h, .len = w * h, .data = pixels };
}

fn append(out: *Bytes, n: u32) !void {
    try out.appendSlice(alloc, std.mem.asBytes(&n));
}

fn answer(out: *Bytes, result: diff.DiffVariant) !void {
    switch (result) {
        .layout => try append(out, 1),
        .pixel => |p| {
            const lines: []const u32 = if (p.diff_lines) |l| l.getItems() else &.{};
            const cols: []const u32 = if (p.diff_cols) |l| l.getItems() else &.{};
            const rgba: []const u8 = if (p.diff_output) |img| std.mem.sliceAsBytes(img.slice()) else &.{};
            try append(out, 0);
            try append(out, p.diff_count);
            try out.appendSlice(alloc, std.mem.asBytes(&p.diff_percentage));
            try append(out, @intCast(lines.len));
            try append(out, @intCast(cols.len));
            try append(out, @intCast(rgba.len));
            try out.appendSlice(alloc, std.mem.sliceAsBytes(lines));
            try out.appendSlice(alloc, std.mem.sliceAsBytes(cols));
            try out.appendSlice(alloc, rgba);
        },
    }
}

fn release(result: diff.DiffVariant) void {
    if (result == .pixel) {
        var p = result.pixel;
        if (p.diff_output) |img| img.deinit(alloc);
        if (p.diff_lines) |*l| l.deinit();
        if (p.diff_cols) |*l| l.deinit();
    }
}

fn hash(bytes: []const u8) [32]u8 {
    var digest: [32]u8 = undefined;
    std.crypto.hash.sha2.Sha256.hash(bytes, &digest, .{});
    return digest;
}

pub fn main(init: std.process.Init) !void {
    const io = init.io;
    const args = try init.minimal.args.toSlice(init.arena.allocator());
    if (std.mem.eql(u8, args[1], "photo")) {
        const src = try image.loadImage(alloc, args[2], .precise);
        defer src.deinit(alloc);
        const dst = try alloc.alloc(u32, 1920 * 1080);
        defer alloc.free(dst);
        for (0..1080) |y| {
            for (0..1920) |x| {
                dst[y * 1920 + x] = src.data[(y * src.height / 1080) * src.width + x * src.width / 1920] | 0xff000000;
            }
        }
        try std.Io.Dir.cwd().writeFile(io, .{ .sub_path = args[3], .data = std.mem.sliceAsBytes(dst) });
        return;
    }
    const batch = std.mem.eql(u8, args[1], "batch");
    const parallel = std.mem.eql(u8, args[1], "parallel");
    const files = parallel or std.mem.eql(u8, args[1], "serial");
    const passes = try std.fmt.parseUnsigned(u32, args[3], 10);
    if (passes == 0) return error.ZeroPasses;
    const fifo = !batch and c.access(args[4], 0) == 0;
    const input = try std.Io.Dir.cwd().readFileAlloc(io, args[2], alloc, .limited(512 << 20));
    defer alloc.free(input);
    var src = input;
    var out: Bytes = .empty;
    defer out.deinit(alloc);
    while (src.len != 0) {
        const w = read(u32, &src);
        const h = read(u32, &src);
        const cw = read(u32, &src);
        const ch = read(u32, &src);
        const t: f64 = @bitCast(read(u64, &src));
        const shade: f32 = @bitCast(read(u32, &src));
        const flags = read(u32, &src);
        const color = read(u32, &src);
        const regions = try alloc.alloc(diff.IgnoreRegion, read(u32, &src));
        defer alloc.free(regions);
        for (regions) |*r| {
            r.* = .{ .x1 = read(u32, &src), .y1 = read(u32, &src), .x2 = read(u32, &src), .y2 = read(u32, &src) };
        }
        const opt = diff.DiffOptions{
            .threshold = t,
            .diff_pixel = color,
            .ignore_regions = if (regions.len > 0) regions else null,
            .capture_diff = flags & 3 != 0,
            .output_diff_mask = flags & 3 == 1,
            .diff_overlay_factor = if (flags & 3 == 3) shade else null,
            .antialiasing = flags & 4 != 0,
            .diff_lines = flags & 8 != 0,
            .diff_cols = flags & 16 != 0,
            .fail_on_layout_change = flags & 32 != 0,
        };
        const strategy = image.ColorDecodingStrategy.fromThreshold(@floatCast(t));
        var a: image.Image = if (files) undefined else raster(&src, w, h);
        var b: image.Image = if (files) undefined else raster(&src, cw, ch);
        var result: diff.DiffVariant = .layout;
        // Only the upstream save path tries encodeBands. Give it a file in
        // memory so neither side has to write the encoded PNG to disk.
        const fd = if (files) std.os.linux.memfd_create("odiff", 0) else 0;
        if (files and std.os.linux.errno(fd) != .SUCCESS) return error.OutputFile;
        defer if (files) {
            _ = std.os.linux.close(@intCast(fd));
        };
        var path_buf: [64]u8 = undefined;
        const path = if (files) try std.fmt.bufPrint(&path_buf, "/proc/self/fd/{d}", .{fd}) else "";
        var decode_ns: u64 = 0;
        var compare_ns: u64 = 0;
        var encode_ns: u64 = 0;
        if (fifo) try toggle(args[4], args[5], "enable\n");
        const start = now(io);
        for (0..passes) |i| {
            if (i != 0) {
                release(result);
                if (files) {
                    a.deinit(alloc);
                    b.deinit(alloc);
                }
            }
            if (files) {
                const before = now(io);
                if (parallel) {
                    const pair = switch (image.loadTwoImages(alloc, args[7], args[8], strategy)) {
                        .ok => |p| p,
                        .err => return error.DecodePair,
                    };
                    a = pair.base;
                    b = pair.compare;
                } else {
                    a = try image.loadImage(alloc, args[7], strategy);
                    b = try image.loadImage(alloc, args[8], strategy);
                }
                if (a.width != w or a.height != h or b.width != cw or b.height != ch) return error.WrongLayout;
                decode_ns += now(io) - before;
            }
            const mid = if (files) now(io) else 0;
            result = try diff.diff(&a, &b, opt, alloc);
            if (files) {
                const end = now(io);
                compare_ns += end - mid;
                try image.saveImageWithFormat(result.pixel.diff_output.?, path, .png);
                encode_ns += now(io) - end;
            }
        }
        const elapsed = now(io) - start;
        if (fifo) try toggle(args[4], args[5], "disable\n");
        try answer(&out, result);
        release(result);
        if (!batch) {
            var buf: [2048]u8 = undefined;
            var stdout = std.Io.File.stdout().writerStreaming(io, &buf);
            const writer = &stdout.interface;
            if (files) {
                const png = try std.Io.Dir.cwd().readFileAlloc(io, path, alloc, .limited(512 << 20));
                try std.Io.Dir.cwd().writeFile(io, .{ .sub_path = args[6], .data = png });
                const decoded = try image.loadImage(alloc, args[6], .precise);
                defer decoded.deinit(alloc);
                if (!std.mem.eql(u8, std.mem.sliceAsBytes(decoded.slice()), out.items[out.items.len - decoded.len * 4 ..])) return error.OutputPixels;
                try writer.print("{{\"base\":\"{x}\",\"comp\":\"{x}\",\"bytes\":{d},\"decode_ns\":{d},\"compare_ns\":{d},\"encode_ns\":{d},", .{ hash(std.mem.sliceAsBytes(a.slice())), hash(std.mem.sliceAsBytes(b.slice())), png.len, decode_ns, compare_ns, encode_ns });
                a.deinit(alloc);
                b.deinit(alloc);
                alloc.free(png);
            } else try writer.writeAll("{");
            try writer.print("\"sha256\":\"{x}\",\"pixels\":{d},\"kernel_ns\":{d}}}\n", .{ hash(out.items), @as(u64, w) * h * passes, elapsed });
            try writer.flush();
        }
    }
    if (batch) try std.Io.Dir.cwd().writeFile(io, .{ .sub_path = args[4], .data = out.items });
}
