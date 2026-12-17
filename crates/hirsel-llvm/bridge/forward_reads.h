// Forward reads through a stack copy whose address a cold call also needs.
#pragma once
#include <llvm/ADT/SetVector.h>
#include <llvm/Analysis/CFG.h>
#include <llvm/Analysis/CaptureTracking.h>
#include <llvm/IR/PassManager.h>
#include <llvm/IR/Dominators.h>
#include <llvm/IR/IntrinsicInst.h>
#include <llvm/IR/IRBuilder.h>
#include <llvm/IR/Module.h>

namespace hirsel_llvm {
using namespace llvm;

// A move may read the bytes just filled. Prove the source cannot be
// reached through the destination, including via an earlier escape.
static bool overwrittenFill(MemSetInst &Fill, DominatorTree &DT) {
  auto *Copy = dyn_cast_or_null<MemTransferInst>(Fill.getNextNode());
  if (!Copy || Fill.isVolatile() || Copy->isVolatile() ||
      Fill.hasOperandBundles() || Copy->hasOperandBundles() ||
      !isa<ConstantInt>(Fill.getLength()) || Fill.getLength() != Copy->getLength() ||
      Fill.getRawDest() != Copy->getRawDest())
    return false;
  auto *Source = dyn_cast<AllocaInst>(Copy->getRawSource());
  if (!Source || !Source->isStaticAlloca() || Source->isUsedWithInAlloca() ||
      Source->isSwiftError()) return false;
  SmallSetVector<Value *, 16> Derived;
  Derived.insert(Source);
  for (unsigned Index = 0; Index < Derived.size(); ++Index) {
    Value *V = Derived[Index];
    if (V == Copy->getRawDest()) return false;
    for (Use &U : V->uses()) {
      auto *I = cast<Instruction>(U.getUser());
      auto Capture = DetermineUseCaptureKind(U, Source);
      if (capturesAnything(Capture.UseCC) && isPotentiallyReachable(I, Copy, nullptr, &DT))
        return false;
      if (capturesAnything(Capture.ResultCC)) Derived.insert(I);
    }
  }
  return true;
}

struct SnapshotUses {
  DenseMap<LoadInst *, uint64_t> Loads;
  CallBase *Cold = nullptr;
};

static bool snapshotUses(AllocaInst &Scratch, uint64_t Size,
                         MemCpyInst &Copy, const DataLayout &DL,
                         SnapshotUses &Uses) {
  SmallVector<std::pair<Value *, uint64_t>, 8> Work{{&Scratch, 0}};
  while (!Work.empty()) {
    auto [Ptr, Offset] = Work.pop_back_val();
    for (Use &U : Ptr->uses()) {
      auto *User = dyn_cast<Instruction>(U.getUser());
      if (User == &Copy && &U == &Copy.getArgOperandUse(0))
        continue;
      if (auto *GEP = dyn_cast_or_null<GetElementPtrInst>(User)) {
        APInt Delta(DL.getIndexTypeSizeInBits(GEP->getType()), 0);
        if (&U != &GEP->getOperandUse(0) ||
            !GEP->accumulateConstantOffset(DL, Delta) ||
            Delta.isNegative() || Delta.ugt(Size - Offset))
          return false;
        Work.emplace_back(GEP, Offset + Delta.getZExtValue());
        continue;
      }
      if (auto *Load = dyn_cast_or_null<LoadInst>(User)) {
        TypeSize Width = DL.getTypeStoreSize(Load->getType());
        if (!Load->isSimple() || Width.isScalable() || Width.getFixedValue() > Size - Offset)
          return false;
        Uses.Loads[Load] = Offset;
        continue;
      }
      auto *Call = dyn_cast_or_null<CallBase>(User);
      if (Offset != 0 || !Call || Uses.Cold || !Call->isArgOperand(&U) ||
          !Call->hasFnAttr(Attribute::Cold))
        return false;
      unsigned Arg = Call->getArgOperandNo(&U);
      if (!Call->doesNotCapture(Arg) || !Call->onlyReadsMemory(Arg))
        return false;
      Uses.Cold = Call;
    }
  }
  return Uses.Cold && !Uses.Loads.empty();
}

// Order the acyclic part of the CFG from the copy to its readers. A back edge
// into the copy itself starts another snapshot and needs no input from this one.
static bool snapshotBlocks(MemCpyInst &Copy, const SnapshotUses &Uses,
                           DominatorTree &DT, SmallVectorImpl<BasicBlock *> &Order,
                           DenseMap<BasicBlock *, unsigned> &Readers) {
  SmallSetVector<BasicBlock *, 16> Region;
  BasicBlock *Entry = Copy.getParent();
  auto Add = [&](Instruction *Use) {
    if (!DT.dominates(&Copy, Use)) return false;
    ++Readers[Use->getParent()];
    Region.insert(Use->getParent());
    return true;
  };
  if (!Add(Uses.Cold)) return false;
  for (auto [Load, Offset] : Uses.Loads)
    if (!Add(Load)) return false;
  for (unsigned I = 0; I < Region.size(); ++I) {
    BasicBlock *BB = Region[I];
    if (!isa<CondBrInst, UncondBrInst, SwitchInst, ReturnInst, UnreachableInst>(
            BB->getTerminator()))
      return false;
    if (BB == Entry) continue;
    for (BasicBlock *Pred : predecessors(BB)) {
      if (!DT.dominates(&Copy, Pred->getTerminator())) return false;
      Region.insert(Pred);
    }
  }
  DenseMap<BasicBlock *, unsigned> Incoming;
  for (BasicBlock *BB : Region) {
    Readers.try_emplace(BB, 0);
    if (BB != Entry) Incoming[BB] = pred_size(BB);
  }
  Order.push_back(Entry);
  for (unsigned I = 0; I < Order.size(); ++I)
    for (BasicBlock *Next : successors(Order[I]))
      if (Next != Entry && Incoming.contains(Next) && --Incoming[Next] == 0)
        Order.push_back(Next);
  return Order.size() == Region.size();
}

static bool snapshotBarrier(Instruction &I) {
  if (auto *Intrinsic = dyn_cast<IntrinsicInst>(&I))
    if (Intrinsic->getIntrinsicID() == Intrinsic::experimental_noalias_scope_decl)
      return false;
  return !I.isTerminator() &&
         (I.mayHaveSideEffects() || I.maySynchronize() || I.isLifetimeStartOrEnd() ||
          (isa<CallBase>(I) && !isa<IntrinsicInst>(I)));
}

static bool forwardSnapshot(MemCpyInst &Copy, DominatorTree &DT) {
  auto *Scratch = dyn_cast<AllocaInst>(Copy.getRawDest());
  auto *Length = dyn_cast<ConstantInt>(Copy.getLength());
  if (!Scratch || !Scratch->isStaticAlloca() || !Length || Length->isZero() ||
      Copy.isVolatile() || Copy.getSourceAddressSpace() != Scratch->getAddressSpace())
    return false;
  const DataLayout &DL = Copy.getModule()->getDataLayout();
  auto Size = Scratch->getAllocationSize(DL);
  if (!Size || Size->isScalable() || Length->getValue() != Size->getFixedValue())
    return false;
  SnapshotUses Uses;
  if (!snapshotUses(*Scratch, Size->getFixedValue(), Copy, DL, Uses))
    return false;
  SmallVector<BasicBlock *, 16> Order;
  DenseMap<BasicBlock *, unsigned> Readers;
  if (!snapshotBlocks(Copy, Uses, DT, Order, Readers)) return false;

  IRBuilder<> AtCopy(&Copy);
  Value *Original = AtCopy.CreateFreeze(Copy.getRawSource(), "snapshot.original");
  DenseMap<BasicBlock *, Value *> SourceAtExit;
  BasicBlock *Entry = Copy.getParent();
  for (BasicBlock *BB : Order) {
    auto It = BB == Entry ? std::next(Copy.getIterator()) : BB->begin();
    Value *Source = Original;
    if (BB != Entry) {
      auto Preds = predecessors(BB);
      Source = SourceAtExit.lookup(*Preds.begin());
      if (!llvm::all_of(Preds, [&](BasicBlock *P) { return SourceAtExit.lookup(P) == Source; })) {
        auto *Phi = PHINode::Create(Source->getType(), pred_size(BB),
                                    "snapshot.source", BB->begin());
        for (BasicBlock *P : Preds) Phi->addIncoming(SourceAtExit.lookup(P), P);
        Source = Phi;
      }
    }
    unsigned Remaining = Readers.lookup(BB);
    bool LiveOut = llvm::any_of(successors(BB), [&](BasicBlock *Next) {
      return Next != Entry && Readers.contains(Next);
    });
    while (It != BB->end() && (Remaining || LiveOut)) {
      Instruction &I = *It++;
      if (auto *Load = dyn_cast<LoadInst>(&I); Load && Uses.Loads.contains(Load)) {
        IRBuilder<> B(Load);
        B.SetCurrentDebugLocation(Load->getDebugLoc());
        // Memory metadata for the stack slot need not apply to the source.
        Value *At = B.CreateConstGEP1_64(B.getInt8Ty(), Source, Uses.Loads.lookup(Load));
        auto *Forwarded = B.CreateAlignedLoad(Load->getType(), At, Align(1));
        Load->replaceAllUsesWith(Forwarded);
        Load->eraseFromParent();
        --Remaining;
      } else if (snapshotBarrier(I) || &I == Uses.Cold) {
        // The source may change or go out of scope. Keep the original bytes
        // in the slot before that can happen, or before the callee reads it.
        if (Source != Scratch) {
          IRBuilder<> B(&I);
          B.CreateMemMove(Scratch, Copy.getDestAlign(), Source, Align(1),
                          Copy.getLength());
          Source = Scratch;
        }
        if (&I == Uses.Cold) --Remaining;
      }
    }
    SourceAtExit[BB] = Source;
  }
  Copy.eraseFromParent();
  return true;
}

// A selected result can stay in its producer's storage while the caller
// checks or mutates it. Publishing to the caller still waits for success.
static bool forwardPrivateMove(MemTransferInst &Copy, DominatorTree &DT) {
  auto *Dest = dyn_cast<AllocaInst>(Copy.getRawDest());
  auto *Length = dyn_cast<ConstantInt>(Copy.getLength());
  Value *Source = Copy.getRawSource();
  if (!Dest || !Dest->isStaticAlloca() || !Length || Length->getValue().ult(32) ||
      Copy.isVolatile() || Source->getType() != Dest->getType()) return false;
  const auto &DL = Copy.getModule()->getDataLayout();
  auto Size = Dest->getAllocationSize(DL);
  if (!Size || Size->isScalable() || !Length->equalsInt(Size->getFixedValue())) return false;

  SmallSetVector<Value *, 8> Inputs;
  if (auto *Join = dyn_cast<PHINode>(Source))
    for (Value *V : Join->incoming_values()) Inputs.insert(V);
  else
    Inputs.insert(Source);
  for (Value *V : Inputs) {
    auto *Slot = dyn_cast<AllocaInst>(V);
    if (!Slot || Slot == Dest || !Slot->isStaticAlloca() || Slot->getAlign() < Dest->getAlign())
      return false;
    auto Bytes = Slot->getAllocationSize(DL);
    if (!Bytes || Bytes->isScalable() || Bytes->getFixedValue() < Size->getFixedValue())
      return false;
  }

  SmallSetVector<BasicBlock *, 16> After;
  BasicBlock *Block = Copy.getParent();
  After.insert(succ_begin(Block), succ_end(Block));
  for (unsigned I = 0; I < After.size(); ++I) {
    if (After[I] == Block) return false;
    After.insert(succ_begin(After[I]), succ_end(After[I]));
  }
  auto Later = [&](Instruction *I) {
    return I->getParent() == Block ? Copy.comesBefore(I) : After.contains(I->getParent());
  };
  SmallVector<Instruction *, 8> Remove;
  auto Check = [&](SmallSetVector<Value *, 8> &Work, bool Input) {
    for (unsigned Index = 0; Index < Work.size(); ++Index) {
      Value *V = Work[Index];
      for (Use &U : V->uses()) {
        auto *I = cast<Instruction>(U.getUser());
        if (I == &Copy) continue;
        if (auto *Life = dyn_cast<LifetimeIntrinsic>(I)) {
          if (Later(I) && Life->getIntrinsicID() == Intrinsic::lifetime_start) return false;
          if (!Input || Later(I)) Remove.push_back(I);
          continue;
        }
        if (auto *Clear = dyn_cast<MemSetInst>(I); !Input && Clear && !Clear->isVolatile() &&
            V == Dest && I->getParent() == Block && I->comesBefore(&Copy)) {
          Remove.push_back(I);
          continue;
        }
        if (Input ? Later(I) : !DT.dominates(&Copy, I)) return false;
        if (isa<GetElementPtrInst>(I) || (Input && isa<PHINode, SelectInst>(I))) {
          Work.insert(I);
        } else if (auto *Load = dyn_cast<LoadInst>(I)) {
          if (!Load->isSimple()) return false;
        } else if (auto *Store = dyn_cast<StoreInst>(I)) {
          if (!Store->isSimple() || Store->getPointerOperand() != V || Store->getValueOperand() == V)
            return false;
        } else if (auto *Call = dyn_cast<CallBase>(I)) {
          if ((isa<IntrinsicInst>(I) && !isa<MemIntrinsic>(I)) ||
              !Call->isArgOperand(&U)) return false;
          unsigned Arg = Call->getArgOperandNo(&U);
          Function *F = Call->getCalledFunction();
          if (!Call->doesNotCapture(Arg) &&
              !(F && F->getAttributes().hasParamAttr(Arg, "hirsel-scoped-place")))
            return false;
        } else return false;
      }
    }
    return true;
  };
  SmallSetVector<Value *, 8> Outputs;
  Outputs.insert(Dest);
  if (!Check(Outputs, false) || !Check(Inputs, true)) return false;
  for (auto *I : Remove) I->eraseFromParent();
  Copy.eraseFromParent();
  Dest->replaceAllUsesWith(Source);
  Dest->eraseFromParent();
  return true;
}

static bool forwardSnapshotReads(Function &F, FunctionAnalysisManager &AM) {
  SmallVector<MemCpyInst *, 4> Copies;
  for (BasicBlock &BB : F)
    for (Instruction &I : BB)
      if (auto *Copy = dyn_cast<MemCpyInst>(&I); Copy && isa<AllocaInst>(Copy->getRawDest()))
        Copies.push_back(Copy);
  if (Copies.empty()) return false;
  auto &DT = AM.getResult<DominatorTreeAnalysis>(F);
  bool Changed = false;
  for (MemCpyInst *Copy : Copies) Changed |= forwardSnapshot(*Copy, DT);
  return Changed;
}
}
