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
#include <llvm/IR/Dominators.h>
#include <llvm/IR/IRBuilder.h>
#include <llvm/IR/IntrinsicInst.h>
#include <llvm/IR/Module.h>
#include <llvm/Support/CommandLine.h>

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
        if (any_of(slot->users(), [](User *u) { return isa<PHINode>(u); }) &&
            none_of(slot->users(), [](User *u) { return isa<LifetimeIntrinsic>(u); }))
            slots.push_back(slot);
    }
    if (slots.empty()) return;
    DominatorTree dom(f);
    SmallPtrSet<BasicBlock *, 16> cyclic;
    for (auto it = scc_begin(&f); !it.isAtEnd(); ++it)
        if (it.hasCycle()) cyclic.insert(it->begin(), it->end());
    BasicBlock *entry = &f.getEntryBlock();
    for (AllocaInst *slot : slots) {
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
        call->setCalledFunction(thunk);
        call->setCallingConv(CallingConv::PreserveMost);
    }
    IRBuilder<> builder(BasicBlock::Create(m.getContext(), "", thunk));
    auto *status = builder.CreateCall(runtime, {thunk->getArg(0), thunk->getArg(1)});
    status->setAttributes(runtime->getAttributes());
    builder.CreateRet(status);
}

extern "C" void hirsel_llvm_prepare_codegen(LLVMModuleRef module, int profile, uint64_t frame_limit) {
    if (profile != HIRSEL_CODEGEN_DEV)
        for (llvm::Function &f : *llvm::unwrap(module))
            if (!f.isDeclaration()) begin_conditional_slots(f);
    outline_step_refill(*llvm::unwrap(module));
    if (profile == HIRSEL_CODEGEN_SPEED) hirsel_llvm_align_release_functions(module);
    if (profile == HIRSEL_CODEGEN_DEV) hirsel_llvm_promote_development_slots(module);
#ifdef HIRSEL_PROFILE_FRAME_POINTERS
    hirsel_llvm_configure_codegen(module, 1, frame_limit);
#else
    hirsel_llvm_configure_codegen(module, 0, frame_limit);
#endif
}
