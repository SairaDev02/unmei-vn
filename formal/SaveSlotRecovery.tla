---------------------------- MODULE SaveSlotRecovery ----------------------------
(******************************************************************************)
(* Bounded safety model of the four sibling save slots (ADR 0006).            *)
(*                                                                            *)
(* The model covers:                                                          *)
(*   - the canonical slot set: three manual slots plus the autosave;          *)
(*   - one atomic write at a time: bytes first land in a staged temporary    *)
(*     and only the rename (Commit) makes them committed slot content;        *)
(*   - a crash before the rename preserves the prior slot and a crash after   *)
(*     the rename keeps the committed new slot;                               *)
(*   - the optional legacy import (stage, commit, retire): the legacy file    *)
(*     stays importable until a committed slot holds it, so a retry converges;*)
(*   - the additive version floor: version 0 and anything above               *)
(*     SAVE_VERSION are refused at read time;                                 *)
(*   - exact resume: an admitted read returns exactly the committed content   *)
(*     of a slot, never staged bytes and never a lossy value.                 *)
(******************************************************************************)

EXTENDS Naturals, TLC

CONSTANTS
    SAVE_VERSION,
    ManualSlots,
    AutoSlot

Slots == ManualSlots \cup {AutoSlot}

Empty == "empty"
Legacy == "legacyV1"
FreshA == "freshA"
FreshB == "freshB"
BadZero == "versionZero"
BadFuture == "versionFuture"

Fresh == {FreshA, FreshB}
ValidContent == {Legacy, FreshA, FreshB}
BadVersions == {BadZero, BadFuture}
Contents == {Empty} \cup ValidContent \cup BadVersions
ReadResults == {"idle", "unreadable"} \cup Contents

VersionOf(c) ==
    CASE c = Legacy -> 1
      [] c = FreshA \/ c = FreshB -> SAVE_VERSION
      [] c = BadZero -> 0
      [] c = BadFuture -> SAVE_VERSION + 1
      [] OTHER -> 0

(* The additive floor: 1..=SAVE_VERSION loads, everything else is refused. *)
Admissible(c) ==
    c # Empty /\ VersionOf(c) >= 1 /\ VersionOf(c) <= SAVE_VERSION

VARIABLES
    slots,            (* committed slot content *)
    snapshot,         (* committed slots as they were when the write staged *)
    stagedSlot,       (* the slot the in-flight write targets, or "none" *)
    stagedPayload,    (* the bytes sitting in the temporary file *)
    recovered,        (* the last transition was a crash of a staged write *)
    committed,        (* the last transition was the rename of a staged write *)
    committedSlot,    (* the slot the rename targeted *)
    committedPayload, (* the bytes the rename made committed *)
    legacy,           (* the legacy file while it is still importable *)
    lastRead          (* the outcome of the last read attempt, or "idle" *)

vars == <<slots, snapshot, stagedSlot, stagedPayload, recovered, committed,
          committedSlot, committedPayload, legacy, lastRead>>

ManualPerms ==
    { [s \in Slots |-> IF s \in ManualSlots THEN p[s] ELSE s]
    : p \in Permutations(ManualSlots) }

Init ==
    /\ slots = [s \in Slots |-> Empty]
    /\ snapshot = [s \in Slots |-> Empty]
    /\ stagedSlot = "none"
    /\ stagedPayload = Empty
    /\ recovered = FALSE
    /\ committed = FALSE
    /\ committedSlot = AutoSlot
    /\ committedPayload = Empty
    /\ legacy = Legacy
    /\ lastRead = "idle"

Stage(u, p) ==
    /\ stagedSlot = "none"
    /\ stagedSlot' = u
    /\ stagedPayload' = p
    /\ snapshot' = slots
    /\ recovered' = FALSE
    /\ committed' = FALSE
    /\ committedSlot' = AutoSlot
    /\ committedPayload' = Empty
    /\ lastRead' = "idle"
    /\ UNCHANGED <<slots, legacy>>

StageWrite(u, p) ==
    /\ p \in Fresh
    /\ slots[u] # p
    /\ Stage(u, p)

StageImport(u) ==
    /\ u \in ManualSlots
    /\ legacy # Empty
    /\ Stage(u, legacy)

(* The rename: the new committed content is the pre-stage snapshot with only
   the staged target replaced, never any other slot. *)
Commit ==
    /\ stagedSlot # "none"
    /\ slots' = [snapshot EXCEPT ![stagedSlot] = stagedPayload]
    /\ stagedSlot' = "none"
    /\ stagedPayload' = Empty
    /\ committed' = TRUE
    /\ committedSlot' = stagedSlot
    /\ committedPayload' = stagedPayload
    /\ recovered' = FALSE
    /\ lastRead' = "idle"
    /\ UNCHANGED <<snapshot, legacy>>

(* A crash discards the staged bytes and leaves every committed slot as it was
   when the write staged: before the rename that is the prior slot, and after
   the rename the committed new slot is already durable. *)
Crash ==
    /\ stagedSlot # "none"
    /\ stagedSlot' = "none"
    /\ stagedPayload' = Empty
    /\ recovered' = TRUE
    /\ committed' = FALSE
    /\ committedSlot' = AutoSlot
    /\ committedPayload' = Empty
    /\ lastRead' = "idle"
    /\ UNCHANGED <<slots, snapshot, legacy>>

RetireLegacy ==
    /\ legacy # Empty
    /\ stagedSlot = "none"
    /\ \E u \in ManualSlots : slots[u] = legacy
    /\ legacy' = Empty
    /\ recovered' = FALSE
    /\ committed' = FALSE
    /\ committedSlot' = AutoSlot
    /\ committedPayload' = Empty
    /\ snapshot' = slots
    /\ lastRead' = "idle"
    /\ UNCHANGED <<slots, stagedSlot, stagedPayload>>

(* A foreign build or a damaged disk leaves a file the floor rejects. *)
Corrupt(u, bad) ==
    /\ bad \in BadVersions
    /\ stagedSlot = "none"
    /\ slots' = [slots EXCEPT ![u] = bad]
    /\ snapshot' = slots'
    /\ recovered' = FALSE
    /\ committed' = FALSE
    /\ committedSlot' = AutoSlot
    /\ committedPayload' = Empty
    /\ lastRead' = "idle"
    /\ UNCHANGED <<stagedSlot, stagedPayload, legacy>>

Read(u) ==
    /\ lastRead' =
         IF slots[u] = Empty THEN Empty
         ELSE IF Admissible(slots[u]) THEN slots[u]
         ELSE "unreadable"
    /\ snapshot' = slots
    /\ recovered' = FALSE
    /\ committed' = FALSE
    /\ committedSlot' = AutoSlot
    /\ committedPayload' = Empty
    /\ UNCHANGED <<slots, stagedSlot, stagedPayload, legacy>>

Next ==
    \/ \E u \in Slots, p \in Fresh : StageWrite(u, p)
    \/ \E u \in ManualSlots : StageImport(u)
    \/ Commit
    \/ Crash
    \/ RetireLegacy
    \/ \E u \in Slots, bad \in BadVersions : Corrupt(u, bad)
    \/ \E u \in Slots : Read(u)

Spec == Init /\ [][Next]_vars

TypeOK ==
    /\ slots \in [Slots -> Contents]
    /\ snapshot \in [Slots -> Contents]
    /\ stagedSlot \in Slots \cup {"none"}
    /\ stagedPayload \in {Empty} \cup ValidContent
    /\ recovered \in BOOLEAN
    /\ committed \in BOOLEAN
    /\ committedSlot \in Slots
    /\ committedPayload \in {Empty} \cup ValidContent
    /\ legacy \in {Legacy, Empty}
    /\ lastRead \in ReadResults

(* While new bytes are staged, no committed slot has moved: a reader sees the
   prior slot and a crash before the rename cannot lose it. *)
StagingIsInvisible ==
    stagedSlot # "none" => slots = snapshot

(* A crash of a staged write leaves every committed slot exactly as it was. *)
CrashPreservesCommitted ==
    recovered => slots = snapshot

(* The rename commits the staged payload to its one target and touches no other
   slot, so a crash after the rename keeps exactly the new slot. *)
CommitAppliesStaged ==
    committed =>
        /\ stagedSlot = "none"
        /\ slots = [snapshot EXCEPT ![committedSlot] = committedPayload]

(* A fresh write's staged bytes are never visible as committed content before
   the rename commits them. *)
StagedNotCommitted ==
    stagedSlot # "none" /\ stagedPayload \in Fresh
        => snapshot[stagedSlot] # stagedPayload

(* No read of a version-0 or newer-than-SAVE_VERSION file is ever admitted.
   Stated against VersionOf directly, so a weakened Admissible cannot weaken
   the invariant. *)
VersionFloor ==
    lastRead \in {"idle", Empty, "unreadable"}
        \/ (VersionOf(lastRead) >= 1 /\ VersionOf(lastRead) <= SAVE_VERSION)

(* Any content a read admits is exactly the committed content of a slot. *)
ExactResume ==
    lastRead \in Contents => \E u \in Slots : slots[u] = lastRead

=============================================================================
