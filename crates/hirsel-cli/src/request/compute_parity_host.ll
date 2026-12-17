%Api = type { i32, i32, i64, ptr, i64, ptr, ptr, ptr, ptr, ptr, ptr, ptr, ptr, ptr }
%Control = type { i32, i32, i32, i32, i32, i32, i32, i32, i64 }
%Trace = type { i32, i32, i64, i64, i64, i64, i64 }
declare ptr @HC_PRODUCT()
declare i64 @read(i32, ptr, i64)
declare i64 @write(i32, ptr, i64)
declare i32 @memcmp(ptr, ptr, i64)
declare void @exit(i32) noreturn

define internal void @require(i1 %ok, i32 %code) {
  br i1 %ok, label %done, label %error
error:
  call void @exit(i32 %code)
  unreachable
done:
  ret void
}

define internal void @transfer(ptr %io, i32 %fd, ptr %base, i64 %len) {
entry:
  br label %loop
loop:
  %at = phi i64 [0, %entry], [%next, %more]
  %left = sub i64 %len, %at
  %end = icmp eq i64 %left, 0
  br i1 %end, label %done, label %more
more:
  %p = getelementptr i8, ptr %base, i64 %at
  %n = call i64 %io(i32 %fd, ptr %p, i64 %left)
  %progress = icmp sgt i64 %n, 0
  call void @require(i1 %progress, i32 10)
  %next = add i64 %at, %n
  br label %loop
done:
  ret void
}

define internal void @skip(i64 %len) {
entry:
  %buffer = alloca [4096 x i8]
  br label %loop
loop:
  %left = phi i64 [%len, %entry], [%rest, %loop]
  %small = icmp ule i64 %left, 4096
  %n = select i1 %small, i64 %left, i64 4096
  call void @transfer(ptr @read, i32 0, ptr %buffer, i64 %n)
  %rest = sub i64 %left, %n
  br i1 %small, label %done, label %loop
done:
  ret void
}

define internal void @emit(i32 %value) {
  %p = alloca i32
  store i32 %value, ptr %p
  call void @transfer(ptr @write, i32 1, ptr %p, i64 4)
  ret void
}

define internal %Control @control(ptr %get, ptr %instance) {
  %p = call ptr %get(ptr %instance)
  %valid = icmp ne ptr %p, null
  call void @require(i1 %valid, i32 11)
  %record = load %Control, ptr %p, align 1
  %version = extractvalue %Control %record, 0
  %ok = icmp eq i32 %version, 2
  call void @require(i1 %ok, i32 11)
  ret %Control %record
}

define internal ptr @span(ptr %base, i64 %size, i32 %offset, i32 %len) {
  %start = zext i32 %offset to i64
  %n = zext i32 %len to i64
  %end = add i64 %start, %n
  %fits = icmp ule i64 %end, %size
  call void @require(i1 %fits, i32 12)
  %p = getelementptr i8, ptr %base, i64 %start
  ret ptr %p
}

define internal void @details(ptr %detail, ptr %get, ptr %instance, ptr %base, i64 %size) {
entry:
  br label %loop
loop:
  %index = phi i32 [0, %entry], [%next, %item]
  %status = call i32 %detail(ptr %instance, i32 %index)
  %end = icmp eq i32 %status, 6
  br i1 %end, label %done, label %item
item:
  %ok = icmp eq i32 %status, 0
  call void @require(i1 %ok, i32 13)
  %c = call %Control @control(ptr %get, ptr %instance)
  %offset = extractvalue %Control %c, 4
  %length = extractvalue %Control %c, 5
  %valid = icmp eq i32 %length, 32
  call void @require(i1 %valid, i32 13)
  %p = call ptr @span(ptr %base, i64 %size, i32 %offset, i32 %length)
  %projected = load i64, ptr %p, align 1
  %record = bitcast i64 %projected to <2 x i32>
  %kind = extractelement <2 x i32> %record, i32 0
  %site = extractelement <2 x i32> %record, i32 1
  %tag = extractvalue %Control %c, 6
  %location = extractvalue %Control %c, 7
  %samekind = icmp eq i32 %tag, %kind
  %samesite = icmp eq i32 %location, %site
  %same = and i1 %samekind, %samesite
  call void @require(i1 %same, i32 13)
  call void @transfer(ptr @write, i32 1, ptr %p, i64 24)
  %next = add i32 %index, 1
  %more = icmp ne i32 %next, 0
  call void @require(i1 %more, i32 13)
  br label %loop
done:
  call void @emit(i32 0)
  ret void
}

define internal i32 @invoke(ptr %instance, ptr %base, %Api %api, %Trace %trace, i32 %id, i32 %n, i1 %opening) {
  %size = extractvalue %Api %api, 2
  %get = extractvalue %Api %api, 8
  %begin = extractvalue %Api %api, 9
  %run = extractvalue %Api %api, 10
  %detail = extractvalue %Api %api, 11
  %release = extractvalue %Api %api, 12
  %before = call %Control @control(ptr %get, ptr %instance)
  %phase = extractvalue %Control %before, 1
  %held = icmp eq i32 %phase, 5
  %bytes = extractvalue %Trace %trace, 3
  %steps = extractvalue %Trace %trace, 4
  %key0 = extractvalue %Trace %trace, 5
  %key1 = extractvalue %Trace %trace, 6
  %lo = select i1 %held, i64 0, i64 %key0
  %hi = select i1 %held, i64 0, i64 %key1
  %length = zext i32 %n to i64
  %start = call i32 %begin(ptr %instance, i32 %id, i32 %n, i64 %bytes, i64 %steps, i64 %lo, i64 %hi)
  switch i32 %start, label %invalid [
    i32 0, label %stage
    i32 3, label %earlystop
    i32 4, label %credit
    i32 5, label %refused
  ]
credit:
  %charge = extractvalue %Control %before, 8
  %over = icmp ugt i64 %charge, %bytes
  %short = and i1 %held, %over
  call void @require(i1 %short, i32 14)
  br label %refused
refused:
  call void @skip(i64 %length)
  call void @emit(i32 %start)
  br label %rest
stage:
  %staged = call %Control @control(ptr %get, ptr %instance)
  %stagephase = extractvalue %Control %staged, 1
  %ready = icmp eq i32 %stagephase, 1
  %input = extractvalue %Control %staged, 2
  %cap = extractvalue %Control %staged, 3
  %exact = icmp eq i32 %n, %cap
  %valid = and i1 %ready, %exact
  call void @require(i1 %valid, i32 15)
  %dest = call ptr @span(ptr %base, i64 %size, i32 %input, i32 %n)
  call void @transfer(ptr @read, i32 0, ptr %dest, i64 %length)
  %result = call i32 %run(ptr %instance)
  switch i32 %result, label %invalid [
    i32 0, label %returned
    i32 1, label %diagnostic
    i32 2, label %diagnostic
    i32 3, label %stop
    i32 5, label %limit
  ]
returned:
  %out = call %Control @control(ptr %get, ptr %instance)
  %outphase = extractvalue %Control %out, 1
  %published = icmp eq i32 %outphase, 2
  %offset = extractvalue %Control %out, 4
  %len = extractvalue %Control %out, 5
  %wire = extractvalue %Trace %trace, 0
  %fits = icmp ule i32 %len, %wire
  %value = and i1 %published, %fits
  call void @require(i1 %value, i32 16)
  %data = call ptr @span(ptr %base, i64 %size, i32 %offset, i32 %len)
  %bytesout = zext i32 %len to i64
  call void @emit(i32 0)
  call void @emit(i32 %len)
  call void @transfer(ptr @write, i32 1, ptr %data, i64 %bytesout)
  br label %settle
diagnostic:
  call void @emit(i32 %result)
  call void @details(ptr %detail, ptr %get, ptr %instance, ptr %base, i64 %size)
  br label %settle
limit:
  call void @emit(i32 5)
  br label %settle
settle:
  %released = call i32 %release(ptr %instance)
  %ok = icmp eq i32 %released, 0
  call void @require(i1 %ok, i32 17)
  br label %rest
rest:
  %after = call %Control @control(ptr %get, ptr %instance)
  %state = extractvalue %Control %after, 1
  switch i32 %state, label %invalid [
    i32 0, label %idle
    i32 4, label %retired
    i32 5, label %machine
  ]
idle:
  %next = select i1 %opening, i32 64, i32 0
  ret i32 %next
machine:
  ret i32 0
retired:
  ret i32 65
earlystop:
  call void @skip(i64 %length)
  br label %stop
stop:
  %terminal = call %Control @control(ptr %get, ptr %instance)
  %last = extractvalue %Control %terminal, 1
  %dead = icmp eq i32 %last, 4
  %kind = extractvalue %Control %terminal, 6
  %index = sub i32 %kind, 32
  %known = icmp ult i32 %index, 2
  %stopped = and i1 %dead, %known
  call void @require(i1 %stopped, i32 18)
  call void @emit(i32 %kind)
  ret i32 66
invalid:
  call void @exit(i32 19)
  unreachable
}

define i32 @main() {
entry:
  %header = alloca %Trace
  %frame = alloca { i32, i32 }
  %table = call ptr @HC_PRODUCT()
  %present = icmp ne ptr %table, null
  call void @require(i1 %present, i32 20)
  %prefix = load {i32, i32}, ptr %table
  %abi = extractvalue {i32, i32} %prefix, 0
  %size = extractvalue {i32, i32} %prefix, 1
  %v2 = icmp eq i32 %abi, 2
  %sized = icmp eq i32 %size, ptrtoint (ptr getelementptr (%Api, ptr null, i32 1) to i32)
  %compatible = and i1 %v2, %sized
  call void @require(i1 %compatible, i32 20)
  %api = load %Api, ptr %table
  %descriptor = extractvalue %Api %api, 3
  %len = extractvalue %Api %api, 4
  %matches = icmp eq i64 %len, HC_LENGTH
  call void @require(i1 %matches, i32 20)
  %cmp = call i32 @memcmp(ptr %descriptor, ptr @expected, i64 %len)
  %same = icmp eq i32 %cmp, 0
  call void @require(i1 %same, i32 20)
  %create = extractvalue %Api %api, 5
  %destroy = extractvalue %Api %api, 6
  %memory = extractvalue %Api %api, 7
  %get = extractvalue %Api %api, 8
  %close = extractvalue %Api %api, 13
  %instance = call ptr %create()
  %created = icmp ne ptr %instance, null
  call void @require(i1 %created, i32 21)
  %base = call ptr %memory(ptr %instance)
  %allocated = icmp ne ptr %base, null
  call void @require(i1 %allocated, i32 21)
  call void @transfer(ptr @read, i32 0, ptr %header, i64 48)
  %trace = load %Trace, ptr %header
  %wire = extractvalue %Trace %trace, 0
  %open = extractvalue %Trace %trace, 1
  %opens = icmp eq i32 %open, 1
  %count = extractvalue %Trace %trace, 2
  br label %loop
loop:
  %at = phi i64 [0, %entry], [%next, %advance]
  %ended = phi i32 [0, %entry], [%end, %advance]
  %done = icmp eq i64 %at, %count
  br i1 %done, label %finish, label %readframe
readframe:
  call void @transfer(ptr @read, i32 0, ptr %frame, i64 8)
  %pair = load {i32, i32}, ptr %frame
  %id = extractvalue {i32, i32} %pair, 0
  %n = extractvalue {i32, i32} %pair, 1
  %fits = icmp ule i32 %n, %wire
  call void @require(i1 %fits, i32 22)
  %live = icmp eq i32 %ended, 0
  br i1 %live, label %execute, label %skip
execute:
  %first = icmp eq i64 %at, 0
  %opening = and i1 %first, %opens
  %outcome = call i32 @invoke(ptr %instance, ptr %base, %Api %api, %Trace %trace, i32 %id, i32 %n, i1 %opening)
  br label %advance
skip:
  %length = zext i32 %n to i64
  call void @skip(i64 %length)
  call void @emit(i32 %ended)
  br label %advance
advance:
  %end = phi i32 [%outcome, %execute], [%ended, %skip]
  %next = add i64 %at, 1
  br label %loop
finish:
  %extra = call i64 @read(i32 0, ptr %frame, i64 1)
  %eof = icmp eq i64 %extra, 0
  call void @require(i1 %eof, i32 22)
  %control = call %Control @control(ptr %get, ptr %instance)
  %phase = extractvalue %Control %control, 1
  %held = icmp eq i32 %phase, 5
  br i1 %held, label %discard, label %destroyed
discard:
  %closed = call i32 %close(ptr %instance)
  %ok = icmp eq i32 %closed, 0
  call void @require(i1 %ok, i32 23)
  br label %destroyed
destroyed:
  call void %destroy(ptr %instance)
  ret i32 0
}
