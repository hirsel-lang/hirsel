import std/[os, strutils, strformat, posix, importutils]
import torchnim

privateAccess(Adam)

proc nowNs(): int64 =
  var ts: Timespec
  discard clock_gettime(CLOCK_MONOTONIC, ts)
  int64(ts.tv_sec) * 1_000_000_000'i64 + int64(ts.tv_nsec)

type PerfCtl = object
  ctlFd: cint
  ackFd: cint

proc openPerfCtl(): PerfCtl =
  if paramCount() == 8: doAssert paramStr(6) == "--perf-fifo"
  let ctlPath = if paramCount() == 8: paramStr(7) else: ""
  let ackPath = if paramCount() == 8: paramStr(8) else: ""
  if ctlPath.len == 0 or ackPath.len == 0:
    return PerfCtl(ctlFd: -1, ackFd: -1)
  let cfd = posix.open(ctlPath.cstring, O_WRONLY)
  let afd = posix.open(ackPath.cstring, O_RDONLY)
  doAssert cfd >= 0 and afd >= 0, "failed to open PERF_CTL_FIFO/PERF_ACK_FIFO"
  PerfCtl(ctlFd: cfd, ackFd: afd)

proc perfSend(p: PerfCtl, cmd: string) =
  if p.ctlFd < 0: return
  doAssert posix.write(p.ctlFd, unsafeAddr cmd[0], cmd.len) == cmd.len
  var buf: array[16, char]
  doAssert posix.read(p.ackFd, addr buf[0], buf.len) == 5
  doAssert equalMem(addr buf[0], "ack\n".cstring, 5)

proc closePerfCtl(p: PerfCtl) =
  if p.ctlFd >= 0: discard posix.close(p.ctlFd)
  if p.ackFd >= 0: discard posix.close(p.ackFd)

proc foldF32(xs: openArray[float32]): uint32 =
  var h: uint32 = 2166136261'u32
  for x in xs:
    var b: uint32
    copyMem(addr b, unsafeAddr x, 4)
    h = h * 31'u32 + b
  h

proc writeDump(path: string, xs: openArray[float32]) =
  if path.len == 0: return
  var buf = newString(xs.len * 4)
  if xs.len > 0:
    copyMem(addr buf[0], unsafeAddr xs[0], buf.len)
  writeFile(path, buf)

proc floats(path: string): seq[float32] =
  let raw = readFile(path)
  doAssert raw.len > 0 and raw.len mod 4 == 0
  result = newSeq[float32](raw.len div 4)
  copyMem(addr result[0], unsafeAddr raw[0], raw.len)

proc main() =
  let row = paramStr(1)
  let size = paramStr(2)
  let iters = parseInt(paramStr(3))
  let dir = paramStr(4)
  let dump = paramStr(5)
  let trace = row == "trace"
  let small = size == "cand"
  let (B, M, K, N, ov) = if small: (7, 33, 65, 17, 40) else: (16, 128, 128, 64, 80)
  let ctl = openPerfCtl()
  defer: closePerfCtl(ctl)
  let train = row == "train_step" or trace
  let data = floats(dir / (if train: "train-weights.f32" else: row & "-" & size & ".f32"))
  var at = 0
  proc input(shape: seq[int], grad = true): Tensor[float32] =
    var n = 1
    for v in shape: n *= v
    result = tensor(data[at ..< at+n], shape, grad)
    at += n
  var output: seq[float32]
  var elapsed: int64
  var loss: float32
  template measure(step: untyped) =
    discard step
    ctl.perfSend("enable\n")
    let started = nowNs()
    for _ in 0 ..< iters: loss = step
    elapsed = nowNs() - started
    ctl.perfSend("disable\n")
    output.add loss

  case row
  of "strided_view_bwd":
    let x = input(@[B, M, 2*K])
    let wt = input(@[B, K, M], false)
    let wa = input(@[B, M, ov], false)
    let wb = input(@[B, M, ov], false)
    proc step(): float32 =
      zeroGrad([x])
      let s = slice(x, 2, 0, 2*K, step = 2)
      let t = transpose(s, 1, 2)
      let a = slice(x, 2, 0, ov*2, step = 2)
      let b = slice(x, 2, ov, ov*3, step = 2)
      let l = sum(s*s+s) + sum(t*wt) + sum(a*wa) + sum(b*wb)
      l.backward()
      l.item
    measure(step())
    output.add x.grad
  of "broadcast_bwd":
    let x = input(@[B, M, K])
    let w = input(@[1, M, K])
    let bias = input(@[1, 1, K])
    proc step(): float32 =
      zeroGrad([x,w,bias])
      let y = x*w+bias
      let l = sum(y*y)
      l.backward()
      l.item
    measure(step())
    output.add x.grad
    output.add w.grad
    output.add bias.grad
  of "bmm_contig", "bmm_strided", "bmm_bcast":
    let contig = row == "bmm_contig"
    let x = input(@[B, M, if contig: K else: 2*K])
    let w = input(@[if row == "bmm_bcast": 1 else: B, K, N])
    let g = input(@[B, M, N], false)
    proc step(): float32 =
      zeroGrad([x, w])
      let a = if contig: x else: slice(x, 2, 0, 2*K, step = 2)
      let l = sum(matmul(a, w)*g)
      l.backward()
      l.item
    measure(step())
    output.add x.grad
    output.add w.grad
  of "train_step", "trace":
    let batch = if small: 32 else: 128
    let digits = floats(dir / "train-digits.f32")
    let params = @[input(@[8,1,3,3]), input(@[8]), input(@[1352,10]), input(@[10])]
    let conv = Conv2d[float32](weight: params[0], bias: params[1], stride: 1, padding: 0)
    let fc = Linear[float32](weight: params[2], bias: params[3])
    var opt = initAdamW(params, lr = 1e-3, beta1 = 0.9, beta2 = 0.999, eps = 1e-8, weightDecay = 0.01)
    var x, logits: Tensor[float32]
    var labels = newSeq[int](batch)
    proc load(first: int) =
      x = tensor(digits[first*784 ..< (first+batch)*784], @[batch,1,28,28], false)
      for i in 0 ..< batch:
        for j in 0 ..< 10:
          if digits[320*784+(first+i)*10+j] == 1: labels[i] = j
    proc step(): float32 =
      opt.zeroGrad()
      let h = maxPool2d(relu(conv.forward(x)), 2, stride = 2)
      logits = fc.forward(flatten(h, 1))
      let l = crossEntropyLoss(logits, labels)
      l.backward()
      opt.step()
      l.item
    proc snapshot() =
      output.add logits.data
      for p in params: output.add p.grad
      for p in params: output.add p.data
      for m in opt.m: output.add m
      for v in opt.v: output.add v
    if trace:
      for i in 0 ..< 10:
        load(i*32)
        output.add step()
        snapshot()
    else:
      load(0)
      measure(step())
      snapshot()
  else: quit("unknown row")
  doAssert at == data.len
  writeDump(dump, output)
  echo &"{{\"row\":\"{row}\",\"size\":\"{size}\",\"iters\":{iters},\"kernel_ns\":{elapsed},\"digest\":{foldF32(output)}}}"

main()
