#include <version>
#ifdef __GLIBC__
#if !__GLIBC_PREREQ(2, 30)
#undef _GLIBCXX_USE_PTHREAD_COND_CLOCKWAIT
#undef _GLIBCXX_USE_PTHREAD_MUTEX_CLOCKLOCK
#undef _GLIBCXX_USE_PTHREAD_RWLOCK_CLOCKLOCK
#endif
#endif

#include "core_passes.h"
#include "aggregate_phi.h"
#include "failure_edges.h"

#include <llvm-c/Support.h>
#include <llvm-c/Target.h>
#include <llvm/ADT/SCCIterator.h>
#include <llvm/Analysis/CFG.h>
#include <llvm/Analysis/ValueTracking.h>
#include <llvm/Analysis/TargetTransformInfo.h>
#include <llvm/IR/Dominators.h>
#include <llvm/IR/InstIterator.h>
#include <llvm/Transforms/Utils/LowerMemIntrinsics.h>
#include <llvm/IR/IRBuilder.h>
#include <llvm/IR/IntrinsicInst.h>
#include <llvm/IR/MDBuilder.h>
#include <llvm/IR/Module.h>
#include <llvm/Support/CommandLine.h>
#include <llvm/Support/Endian.h>
#include <llvm/Transforms/Utils/BasicBlockUtils.h>

extern "C" {
void hirsel_llvm_inline_snapshot_calls(void *module);
LLVMErrorRef hirsel_llvm_optimize_release(LLVMModuleRef module, LLVMTargetMachineRef machine,
    LLVMBool size, LLVMBool prune, LLVMBool prepay_steps, HirselLlvmCounterRangeReport report,
    HirselLlvmSourceRemark source, void *receiver, const uint8_t *lent, size_t lent_len);
LLVMErrorRef hirsel_llvm_optimize_release_partition(LLVMModuleRef module, LLVMTargetMachineRef machine,
    LLVMBool size, LLVMBool prepay_steps, HirselLlvmCounterRangeReport report,
    HirselLlvmSourceRemark source, void *receiver);
LLVMErrorRef hirsel_llvm_specialize_release(LLVMModuleRef module, LLVMTargetMachineRef machine,
    LLVMBool has_lent);
void hirsel_llvm_inline_recursive_leaves(void *module);
void hirsel_llvm_guard_copy_loops(void *module, void *machine) noexcept;
void hirsel_llvm_promote_step_window(void *module);
void hirsel_llvm_promote_step_window_only(void *module);
void hirsel_llvm_finish_partition_functions(void *module);
LLVMErrorRef hirsel_llvm_drop_lent(LLVMModuleRef module, LLVMTargetMachineRef machine);
LLVMErrorRef hirsel_llvm_cleanup_release(LLVMModuleRef module, LLVMTargetMachineRef machine, LLVMBool size);
void hirsel_llvm_release_tail(LLVMModuleRef module, LLVMTargetMachineRef machine);
LLVMErrorRef hirsel_llvm_sweep_release(LLVMModuleRef module, LLVMTargetMachineRef machine);
void hirsel_llvm_if_convert_guarded_checks(LLVMModuleRef module);
void hirsel_llvm_share_cold_sites(void *module);
void hirsel_llvm_share_cold_step_sync(void *module, void *machine,
    HirselLlvmSourceRemark source, void *receiver);
LLVMErrorRef hirsel_llvm_growth_arms_back(LLVMModuleRef module, LLVMTargetMachineRef machine);
void hirsel_llvm_align_release_functions(LLVMModuleRef module);
void hirsel_llvm_promote_development_slots(void *module);
void hirsel_llvm_configure_codegen(LLVMModuleRef module, LLVMBool frame_pointers, uint64_t frame_limit);
}

// The direct bridge and the lazy component can share libLLVM in one process.
// Initialize under the loader lock and use the registered option's occurrence
// to detect a libLLVM instance already initialized by the other bridge.
__attribute__((constructor))
static void initialize_targets() {
    auto *threshold = llvm::cl::getRegisteredOptions().lookup("late-remat-update-threshold");
    if (threshold && threshold->getNumOccurrences() != 0) return;

    // Batch the coalescer's interval updates for rematerializable registers.
    // Hirsel emits line tables without variable records, so the variable
    // location dataflow has nothing to track.
    const char *options[] = {"hirsel", "-late-remat-update-threshold=16",
        "-experimental-debug-variable-locations=false"};
    LLVMParseCommandLineOptions(3, options, nullptr);
    LLVMInitializeX86TargetInfo();
    LLVMInitializeX86Target();
    LLVMInitializeX86TargetMC();
    LLVMInitializeX86AsmPrinter();
    LLVMInitializeX86AsmParser();
    LLVMInitializeAArch64TargetInfo();
    LLVMInitializeAArch64Target();
    LLVMInitializeAArch64TargetMC();
    LLVMInitializeAArch64AsmPrinter();
    LLVMInitializeWebAssemblyTargetInfo();
    LLVMInitializeWebAssemblyTarget();
    LLVMInitializeWebAssemblyTargetMC();
    LLVMInitializeWebAssemblyAsmPrinter();
    LLVMInitializeWebAssemblyAsmParser();
}

extern "C" LLVMTargetMachineRef hirsel_llvm_target_machine(const char *triple, const char *cpu,
    const char *features, int profile, char **message) {
    unsigned major, minor, patch;
    LLVMGetVersion(&major, &minor, &patch);
    if (major != 23 || minor != 1 || patch != 5) {
        *message = LLVMCreateMessage("LLVM component requires pinned LLVM 23.1.5");
        return nullptr;
    }
    LLVMTargetRef target = nullptr;
    if (LLVMGetTargetFromTriple(triple, &target, message)) return nullptr;
    auto machine = LLVMCreateTargetMachine(target, triple, cpu, features,
        profile == HIRSEL_CODEGEN_SIZE ? LLVMCodeGenLevelDefault :
        profile == HIRSEL_CODEGEN_SPEED ? LLVMCodeGenLevelAggressive : LLVMCodeGenLevelNone, LLVMRelocPIC, LLVMCodeModelDefault);
    if (!machine) *message = LLVMCreateMessage("LLVM could not create the target machine");
    return machine;
}

// Specialize only projection::table programs consisting of a tag, a fixed
// relative link and a whole-window result. The width is a descriptor word,
// even when all offsets in the source type are fixed.
static void lowerFixedLinks(llvm::Module &m) {
    using namespace llvm;
    auto *field = m.getFunction("hirsel_core_locator_field");
    if (!field || field->use_empty() || !m.getDataLayout().isLittleEndian()) return;

    constexpr unsigned headerBytes = 4 * 8, rowBytes = 5 * 8;
    constexpr unsigned output = headerBytes + 3 * rowBytes, programBytes = output + 8;
    SmallVector<CallInst *, 16> calls;
    for (Function &f : m)
        for (BasicBlock &block : f)
            for (Instruction &i : block)
                if (auto *c = dyn_cast<CallInst>(&i); c && c->getCalledFunction() == field)
                    calls.push_back(c);
    for (auto *call : calls) {
        auto *bytes = dyn_cast<ConstantInt>(call->getArgOperand(4));
        StringRef program;
        if (!bytes || !bytes->equalsInt(programBytes) ||
            !getConstantStringInfo(call->getArgOperand(3), program, false) || program.size() != programBytes)
            continue;
        auto word = [&](unsigned offset) {
            return support::endian::read64le(program.data() + offset);
        };
        if (word(24) != output || word(output) != UINT64_MAX) continue;
        bool fixed = true;
        for (unsigned i = 0; i != 3; ++i) {
            unsigned row = headerBytes + rowBytes * i;
            uint64_t tag = word(row);
            fixed &= word(i * 8) == row && (tag == 0 || tag == 1 || tag == 2 || tag == 4 || tag == 8) &&
                     word(row + 16) == 1 && word(row + 32) == 0;
        }
        if (!fixed) continue;

        BasicBlock *entry = call->getParent();
        auto *join = entry->splitBasicBlock(call->getIterator());
        entry->getTerminator()->eraseFromParent();
        auto block = [&]() { return BasicBlock::Create(m.getContext(), "", entry->getParent(), join); };
        auto *fail = block(), *commit = block();
        IRBuilder<> b(entry);
        b.SetCurrentDebugLocation(call->getDebugLoc());
        auto *src = call->getArgOperand(2), *dest = call->getArgOperand(1);
        auto load = [&](unsigned off) {
            return b.CreateAlignedLoad(b.getInt64Ty(), b.CreateConstGEP1_64(b.getInt8Ty(), src, off), Align(8));
        };
        Value *base = load(0), *length = load(8), *at = load(16), *width = load(24);
        auto guard = [&](Value *ok) {
            auto *next = block();
            b.CreateCondBr(ok, next, fail, MDBuilder(m.getContext()).createBranchWeights(2000, 1));
            b.SetInsertPoint(next);
        };
        guard(b.CreateAnd(b.CreateICmpUGE(b.CreateAdd(base, length), base), b.CreateICmpULE(at, length)));
        Value *remaining = b.CreateSub(length, at);
        Value *start = b.CreateIntToPtr(b.CreateAdd(base, at), b.getPtrTy());
        auto *cases = b.CreateSwitch(width, fail, 3);
        b.SetInsertPoint(commit);
        auto *child = b.CreatePHI(b.getInt64Ty(), 3);
        for (unsigned i = 0; i != 3; ++i) {
            unsigned row = headerBytes + rowBytes * i, n = 2u << i;
            uint64_t tag = word(row), expected = word(row + 8), offset = word(row + 24);
            if (offset > UINT64_MAX - n) continue;
            auto *arm = block();
            cases->addCase(b.getInt64(n), arm);
            b.SetInsertPoint(arm);
            guard(b.CreateICmpUGE(remaining, b.getInt64(std::max(tag, offset + n))));
            auto read = [&](Value *p, unsigned size) {
                auto *v = b.CreateAlignedLoad(b.getIntNTy(8 * size), p, Align(1));
                return b.CreateZExtOrTrunc(v, b.getInt64Ty());
            };
            if (tag) {
                Value *value = read(start, tag);
                guard(expected == UINT64_MAX ? b.CreateICmpNE(value, b.getInt64(0))
                                             : b.CreateICmpEQ(value, b.getInt64(expected)));
            }
            Value *distance = read(b.CreateConstGEP1_64(b.getInt8Ty(), start, offset), n);
            Value *pos = b.CreateAdd(at, b.getInt64(offset));
            guard(b.CreateAnd(b.CreateICmpNE(distance, b.getInt64(0)), b.CreateICmpULE(distance, pos)));
            child->addIncoming(b.CreateSub(pos, distance), b.GetInsertBlock());
            b.CreateBr(commit);
        }
        b.SetInsertPoint(commit);
        unsigned off = 0;
        for (Value *v : {base, length, static_cast<Value *>(child), width}) {
            b.CreateAlignedStore(v, b.CreateConstGEP1_64(b.getInt8Ty(), dest, off), Align(8));
            off += 8;
        }
        b.CreateBr(join);
        b.SetInsertPoint(fail);
        auto raise = m.getOrInsertFunction("hirsel_core_raise_builtin", b.getVoidTy(), b.getPtrTy(),
                                           b.getInt8Ty(), b.getInt64Ty());
        auto *cause = b.CreateCall(raise, {call->getArgOperand(0), b.getInt8(1), call->getArgOperand(5)});
        cause->addParamAttr(1, Attribute::ZExt);
        b.CreateBr(join);
        b.SetInsertPoint(call);
        auto *result = b.CreatePHI(b.getInt8Ty(), 2);
        result->addIncoming(b.getInt8(0), commit);
        result->addIncoming(b.getInt8(1), fail);
        call->replaceAllUsesWith(result);
        call->eraseFromParent();
    }
}

// A packet stored only for a prefix copy already holds every byte in SSA.
// Each set bit consumes the low half, without touching spare capacity.
static void lowerPacketPrefixes(llvm::Module &m) {
    using namespace llvm;
    auto *copy = m.getFunction("llvm.memcpy.p0.p0.i64");
    if (!copy || !m.getDataLayout().isLittleEndian()) return;
    SmallVector<MemCpyInst *> copies;
    for (User *u : copy->users())
        if (auto *c = dyn_cast<MemCpyInst>(u); c && !c->isVolatile() && !isa<ConstantInt>(c->getLength()))
            copies.push_back(c);
    for (auto *c : copies) {
        auto *slot = dyn_cast<AllocaInst>(c->getRawSource());
        auto *store = dyn_cast_or_null<StoreInst>(c->getPrevNode());
        if (!slot || slot->isArrayAllocation() || !slot->hasNUses(2) ||
            !store || !store->isSimple() || store->getPointerOperand() != slot) continue;
        Value *packet = store->getValueOperand();
        auto *type = dyn_cast<FixedVectorType>(packet->getType());
        if (!type || type != slot->getAllocatedType()) continue;
        auto bits = type->getPrimitiveSizeInBits().getFixedValue();
        if (bits != 128 && bits != 256) continue;

        BasicBlock *entry = c->getParent();
        auto *done = entry->splitBasicBlock(c->getIterator());
        entry->getTerminator()->eraseFromParent();
        auto block = [&] { return BasicBlock::Create(m.getContext(), "", entry->getParent(), done); };
        IRBuilder<> b(entry);
        b.SetCurrentDebugLocation(c->getDebugLoc());
        Value *at = c->getRawDest(), *count = c->getLength();
        auto write = [&](Value *value) {
            b.CreateAlignedStore(value, at, Align(1))->setAAMetadata(c->getAAMetadata());
        };
        auto *wide = block(), *prefix = block();
        b.CreateCondBr(b.CreateICmpEQ(count, b.getInt64(bits / 8)), wide, prefix);
        b.SetInsertPoint(wide);
        write(packet);
        b.CreateBr(done);
        b.SetInsertPoint(prefix);
        for (unsigned bytes = bits / 16; bytes; bytes /= 2) {
            auto *pair = b.CreateBitCast(packet, FixedVectorType::get(b.getIntNTy(bytes * 8), 2));
            auto *low = b.CreateExtractElement(pair, uint64_t(0));
            auto *part = b.CreateAnd(count, bytes);
            auto *present = b.CreateIsNotNull(part);
            auto *take = block(), *next = bytes == 1 ? done : block();
            b.CreateCondBr(present, take, next);
            b.SetInsertPoint(take);
            write(low);
            b.CreateBr(next);
            if (next == done) break;
            b.SetInsertPoint(next);
            at = b.CreateGEP(b.getInt8Ty(), at, part);
            packet = b.CreateSelect(present, b.CreateExtractElement(pair, 1), low);
        }
        c->eraseFromParent();
        store->eraseFromParent();
        slot->eraseFromParent();
    }
}

extern "C" LLVMErrorRef hirsel_llvm_run_release(LLVMModuleRef module, LLVMTargetMachineRef machine,
    LLVMBool size, LLVMBool prune, HirselLlvmCounterRangeReport report, HirselLlvmSourceRemark source,
    void *receiver, const uint8_t *lent, size_t lent_len, HirselLlvmRunTail tail, void *tail_request) {
    auto context = LLVMGetModuleContext(module);
    const auto hint = LLVMGetEnumAttributeKindForName("inlinehint", 10);
    const auto never = LLVMGetEnumAttributeKindForName("noinline", 8);
    // A cold fn's noinline definition takes no hint (LANG-8).
    for (auto f = LLVMGetFirstFunction(module); f; f = LLVMGetNextFunction(f))
        if (!size && LLVMCountBasicBlocks(f) &&
            !LLVMGetEnumAttributeAtIndex(f, LLVMAttributeFunctionIndex, never))
            LLVMAddAttributeAtIndex(f, LLVMAttributeFunctionIndex,
                LLVMCreateEnumAttribute(context, hint, 0));

    hirsel_llvm_inline_snapshot_calls(module);
    lowerPacketPrefixes(*llvm::unwrap(module));
    if (!size) lowerFixedLinks(*llvm::unwrap(module));
    const auto refill = LLVMGetNamedFunction(module, "hirsel_core_step_out");
    if (auto error = hirsel_llvm_optimize_release(module, machine, size, prune,
            refill && LLVMGetFirstUse(refill), report, source, receiver, lent, lent_len))
        return error;
    if (auto error = hirsel_llvm_specialize_release(module, machine, lent_len != 0)) return error;

    if (!size) hirsel_llvm_inline_recursive_leaves(module);
    hirsel_llvm_guard_copy_loops(module, machine);
    hirsel_llvm_promote_step_window(module);
    if (lent_len)
        if (auto error = hirsel_llvm_drop_lent(module, machine)) return error;

    hirsel_scalarize_aggregate_phis(module, context, 1);
    if (auto error = hirsel_llvm_cleanup_release(module, machine, size)) return error;
    if (tail) tail(module, machine, tail_request);
    else hirsel_llvm_release_tail(module, machine);
    if (auto error = hirsel_llvm_sweep_release(module, machine)) return error;

    hirsel_llvm_if_convert_guarded_checks(module);
    hirsel_llvm_share_cold_sites(module);
    hirsel_cold_failure_edges(module, context);
    hirsel_llvm_share_cold_step_sync(module, machine, source, receiver);
    return hirsel_llvm_growth_arms_back(module, machine);
}

extern "C" LLVMErrorRef hirsel_llvm_run_release_partition(LLVMModuleRef module,
    LLVMTargetMachineRef machine, LLVMBool size, HirselLlvmCounterRangeReport report,
    HirselLlvmSourceRemark source, void *receiver) {
    auto context = LLVMGetModuleContext(module);
    lowerPacketPrefixes(*llvm::unwrap(module));
    if (!size) lowerFixedLinks(*llvm::unwrap(module));
    const auto refill = LLVMGetNamedFunction(module, "hirsel_core_step_out");
    if (auto error = hirsel_llvm_optimize_release_partition(module, machine, size,
            refill && LLVMGetFirstUse(refill), report, source, receiver))
        return error;

    hirsel_llvm_guard_copy_loops(module, machine);
    hirsel_llvm_finish_partition_functions(module);
    hirsel_llvm_if_convert_guarded_checks(module);
    hirsel_llvm_share_cold_sites(module);
    hirsel_cold_failure_edges(module, context);
    hirsel_llvm_share_cold_step_sync(module, machine, source, receiver);
    return LLVMErrorSuccess;
}

extern "C" LLVMErrorRef hirsel_llvm_run_standalone_release(
    LLVMModuleRef module, LLVMTargetMachineRef machine) {
    return hirsel_llvm_run_release(module, machine, 0, 0, nullptr, nullptr, nullptr,
        nullptr, 0, nullptr, nullptr);
}

// A private slot can be initialized at its sole exposure. A phi exposes the
// address on the incoming edge, before another arm's storage is selected.
static void sink_slot_initializer(llvm::AllocaInst *slot, llvm::DominatorTree &dom,
                                  const llvm::SmallPtrSetImpl<llvm::BasicBlock *> &cyclic) {
    using namespace llvm;
    MemSetInst *fill = nullptr;
    Instruction *exposure = nullptr;
    PHINode *join = nullptr;
    SmallVector<StoreInst *, 4> fields;
    SmallVector<LifetimeIntrinsic *, 4> markers;
    SmallVector<Value *, 4> pending{slot};
    while (!pending.empty()) {
        Value *ptr = pending.pop_back_val();
        for (Use &u : ptr->uses()) {
            auto *i = cast<Instruction>(u.getUser());
            if (auto *gep = dyn_cast<GetElementPtrInst>(i)) {
                if (!gep->hasAllConstantIndices()) return;
                pending.push_back(gep);
            } else if (auto *store = dyn_cast<StoreInst>(i)) {
                if (!store->isSimple() || !isa<Constant>(store->getValueOperand())) return;
                fields.push_back(store);
            } else if (ptr != slot) {
                return;
            } else if (auto *life = dyn_cast<LifetimeIntrinsic>(i)) {
                if (life->hasOperandBundles()) return;
                markers.push_back(life);
            } else if (auto *set = dyn_cast<MemSetInst>(i)) {
                if (fill || set->isVolatile() || set->hasOperandBundles() ||
                    !isa<ConstantInt>(set->getValue())) return;
                fill = set;
            } else if (exposure) {
                return;
            } else if (auto *phi = dyn_cast<PHINode>(i)) {
                join = phi;
                exposure = join->getIncomingBlock(u)->getTerminator();
                if (!isa<CondBrInst, UncondBrInst, SwitchInst>(exposure)) return;
            } else {
                auto *call = dyn_cast<CallInst>(i);
                if (!call || isa<IntrinsicInst>(call) || !call->isArgOperand(&u)) return;
                exposure = call;
            }
        }
    }
    if (!fill || !exposure) return;
    auto *length = dyn_cast<ConstantInt>(fill->getLength());
    auto size = slot->getAllocationSize(slot->getModule()->getDataLayout());
    if (!length || !size || size->isScalable() || !length->equalsInt(size->getFixedValue())) return;
    auto *from = fill->getParent(), *to = exposure->getParent();
    if (from == to || to->isEHPad() || cyclic.contains(from) || cyclic.contains(to) ||
        !dom.isReachableFromEntry(to) || !dom.dominates(from, to)) return;
    for (auto *store : fields)
        if (store->getParent() != from || !fill->comesBefore(store)) return;
    for (auto *life : markers) {
        if (life->getIntrinsicID() == Intrinsic::lifetime_start) {
            if (!dom.dominates(life, fill)) return;
        } else if (isPotentiallyReachable(life, exposure, nullptr, &dom)) return;
    }
    if (join && exposure->getNumSuccessors() > 1) {
        auto *edge = SplitCriticalEdge(to, join->getParent(), CriticalEdgeSplittingOptions(&dom));
        if (!edge) return;
        exposure = edge->getTerminator();
    }
    llvm::sort(fields, [](auto *a, auto *b) { return a->comesBefore(b); });
    fill->moveBefore(exposure->getIterator());
    for (auto *store : fields) store->moveBefore(exposure->getIterator());
}

// A pointer phi at a join uses each incoming address on its own edge. A
// destination constructed in just one arm can therefore begin in that arm,
// even if a call through the joined pointer can retain a view until return.
// Leave its end at function exit. A begin inside a cycle could invalidate
// bytes reached through a pointer carried from the previous iteration.
static void begin_conditional_slots(llvm::Function &f) {
    using namespace llvm;
    SmallVector<AllocaInst *, 8> slots;
    for (Instruction &i : f.getEntryBlock()) {
        auto *slot = dyn_cast<AllocaInst>(&i);
        if (!slot || !slot->isStaticAlloca() || !slot->getAllocatedType()->isArrayTy() ||
            slot->isUsedWithInAlloca() || slot->isSwiftError()) continue;
        if (any_of(slot->users(), [](User *u) { return isa<PHINode, MemSetInst>(u); }))
            slots.push_back(slot);
    }
    if (slots.empty()) return;
    DominatorTree dom(f);
    SmallPtrSet<BasicBlock *, 16> cyclic;
    for (auto it = scc_begin(&f); !it.isAtEnd(); ++it)
        if (it.hasCycle()) cyclic.insert(it->begin(), it->end());
    BasicBlock *entry = &f.getEntryBlock();
    for (AllocaInst *slot : slots) {
        sink_slot_initializer(slot, dom, cyclic);
        if (none_of(slot->users(), [](User *u) { return isa<PHINode>(u); }) ||
            any_of(slot->users(), [](User *u) { return isa<LifetimeIntrinsic>(u); })) continue;
        BasicBlock *start = nullptr;
        for (Use &u : slot->uses()) {
            auto *inst = dyn_cast<Instruction>(u.getUser());
            if (!inst) { start = entry; break; }
            auto *phi = dyn_cast<PHINode>(inst);
            auto *bb = phi ? phi->getIncomingBlock(u) : inst->getParent();
            if (!dom.isReachableFromEntry(bb)) continue;
            start = start ? dom.findNearestCommonDominator(start, bb) : bb;
            if (start == entry) break;
        }
        while (start && start != entry && cyclic.contains(start))
            start = dom.getNode(start)->getIDom()->getBlock();
        if (start && start != entry && !start->isEHPad() && start->getFirstInsertionPt() != start->end())
            IRBuilder<>(&*start->getFirstInsertionPt()).CreateLifetimeStart(slot);
    }
}

// The metering passes need direct runtime calls. Only after they finish can
// we move the caller-save cost from every checked body to the refill path.
static void outline_step_refill(llvm::Module &m) {
    using namespace llvm;
    auto arch = m.getTargetTriple().getArch();
    if (arch != Triple::x86_64 && arch != Triple::aarch64) return;
    auto *runtime = m.getFunction("hirsel_core_step_out");
    if (!runtime || runtime->use_empty()) return;

    auto *thunk = Function::Create(runtime->getFunctionType(), GlobalValue::InternalLinkage,
                                   "hirsel.step.refill", m);
    thunk->setCallingConv(CallingConv::PreserveMost);
    thunk->setAttributes(runtime->getAttributes());
    thunk->addFnAttr(Attribute::Cold);
    thunk->addFnAttr(Attribute::NoInline);
    for (Use &use : make_early_inc_range(runtime->uses())) {
        auto *call = dyn_cast<CallBase>(use.getUser());
        if (!call || !call->isCallee(&use)) continue;
        // A cold C forwarder has nothing live across its final call. Keep
        // its tail jump: switching conventions here would add two frames
        // and save registers already treated as clobbered by its caller.
        auto *caller = call->getCaller();
        if (call->isTailCall() && call->getCallingConv() == CallingConv::C &&
            caller->getCallingConv() == CallingConv::C && caller->hasLocalLinkage() &&
            caller->hasFnAttribute(Attribute::Cold) && caller->size() == 1 &&
            call->getParent()->size() == 2) {
            auto *ret = dyn_cast<ReturnInst>(call->getNextNode());
            if (ret && ret->getReturnValue() == call) continue;
        }
        call->setCalledFunction(thunk);
        call->setCallingConv(CallingConv::PreserveMost);
    }
    if (thunk->use_empty()) {
        thunk->eraseFromParent();
        return;
    }
    IRBuilder<> builder(BasicBlock::Create(m.getContext(), "", thunk));
    auto *status = builder.CreateCall(runtime, {thunk->getArg(0), thunk->getArg(1)});
    status->setAttributes(runtime->getAttributes());
    builder.CreateRet(status);
}

// Loop idiom recognition can introduce memory intrinsics even when the
// input only contains element operations. Expand after the last such pass.
static void close_memory_operations(llvm::Module &module) {
    using namespace llvm;
    TargetTransformInfo tti(module.getDataLayout());
    SmallVector<MemIntrinsic *, 16> work;
    for (Function &f : module)
        for (Instruction &i : instructions(f))
            if (auto *op = dyn_cast<MemIntrinsic>(&i)) work.push_back(op);
    for (MemIntrinsic *op : work) {
        if (auto *fill = dyn_cast<MemSetInst>(op))
            expandMemSetAsLoop(fill);
        else if (auto *copy = dyn_cast<MemCpyInst>(op))
            expandMemCpyAsLoop(copy, tti);
        else if (auto *move = dyn_cast<MemMoveInst>(op)) {
            if (!expandMemMoveAsLoop(move, tti)) continue;
        } else {
            continue;
        }
        op->eraseFromParent();
    }
}

extern "C" void hirsel_llvm_prepare_codegen(LLVMModuleRef module, int profile, uint64_t frame_limit) {
    if (profile != HIRSEL_CODEGEN_DEV)
        for (llvm::Function &f : *llvm::unwrap(module))
            if (!f.isDeclaration()) begin_conditional_slots(f);
    outline_step_refill(*llvm::unwrap(module));
    if (llvm::unwrap(module)->getNamedMetadata("hirsel.protected"))
        close_memory_operations(*llvm::unwrap(module));
    if (profile == HIRSEL_CODEGEN_SPEED) hirsel_llvm_align_release_functions(module);
    if (profile == HIRSEL_CODEGEN_DEV) {
        lowerPacketPrefixes(*llvm::unwrap(module));
        hirsel_llvm_promote_development_slots(module);
    }
#ifdef HIRSEL_PROFILE_FRAME_POINTERS
    hirsel_llvm_configure_codegen(module, 1, frame_limit);
#else
    hirsel_llvm_configure_codegen(module, 0, frame_limit);
#endif
}
