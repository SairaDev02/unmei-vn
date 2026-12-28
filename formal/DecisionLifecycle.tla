------------------------------ MODULE DecisionLifecycle ------------------------------
(******************************************************************************)
(* Bounded safety model of the Decisions lifecycle (ADR 0008, ADR 0009).      *)
(*                                                                            *)
(* The model covers:                                                          *)
(*   - a decision park and its single in-flight request (PendingDecision);    *)
(*   - MenuState.open buffering a completed answer into HeldDecision instead   *)
(*     of applying it, and resume applying the held answer through the one    *)
(*     apply path;                                                            *)
(*   - a mid-flight load or restart cancelling both PendingDecision and       *)
(*     HeldDecision;                                                          *)
(*   - one-shot resolution with the authored fallback: a park issues at most  *)
(*     one request, so a failure falls back once and is never retried;        *)
(*   - autosave arming only on a model answer, never on the author fallback.  *)
(******************************************************************************)

EXTENDS Naturals

Parked == {"None", "Say", "Decision"}
PendingStates == {"None", "InFlight"}
Buffered == {"None", "Model", "Fallback"}
Triggers == {"None", "Model", "Fallback"}
Phases == {"Live", "Clean"}

VARIABLES
    parked,          (* the runner's park; a completed answer lands on a say *)
    pending,         (* PendingDecision *)
    held,            (* HeldDecision: a completed answer buffered while open *)
    menuOpen,        (* MenuState.open *)
    requests,        (* requests issued for the current park, bounded to 0..1 *)
    autosaveArmed,   (* PendingAutosave *)
    autosaveSource,  (* what armed the pending autosave *)
    lastAutosave,    (* what the most recent autosave write was armed by *)
    phase            (* "Clean" right after a load or restart replacement *)

vars == <<parked, pending, held, menuOpen, requests, autosaveArmed,
          autosaveSource, lastAutosave, phase>>

Init ==
    /\ parked = "None"
    /\ pending = "None"
    /\ held = "None"
    /\ menuOpen = FALSE
    /\ requests = 0
    /\ autosaveArmed = FALSE
    /\ autosaveSource = "None"
    /\ lastAutosave = "None"
    /\ phase = "Live"

ParkDecision ==
    /\ phase = "Live"
    /\ parked # "Decision"
    /\ parked' = "Decision"
    /\ pending' = "None"
    /\ held' = "None"
    /\ requests' = 0
    /\ UNCHANGED <<menuOpen, autosaveArmed, autosaveSource, lastAutosave, phase>>

LeaveSay ==
    /\ phase = "Live"
    /\ parked = "Say"
    /\ parked' = "None"
    /\ UNCHANGED <<pending, held, menuOpen, requests, autosaveArmed,
                   autosaveSource, lastAutosave, phase>>

SpawnRequest ==
    /\ phase = "Live"
    /\ parked = "Decision"
    /\ pending = "None"
    /\ held = "None"
    /\ requests = 0
    /\ pending' = "InFlight"
    /\ requests' = 1
    /\ UNCHANGED <<parked, held, menuOpen, autosaveArmed, autosaveSource,
                   lastAutosave, phase>>

Complete(ans) ==
    /\ phase = "Live"
    /\ ans \in {"Model", "Fallback"}
    /\ pending = "InFlight"
    /\ pending' = "None"
    /\ IF menuOpen
       THEN
           /\ held' = ans
           /\ parked' = "Decision"
           /\ UNCHANGED <<autosaveArmed, autosaveSource, lastAutosave>>
       ELSE
           /\ held' = "None"
           /\ parked' = "Say"
           /\ lastAutosave' = lastAutosave
           /\ IF ans = "Model"
              THEN autosaveArmed' = TRUE /\ autosaveSource' = "Model"
              ELSE UNCHANGED <<autosaveArmed, autosaveSource>>
    /\ UNCHANGED <<menuOpen, requests, phase>>

OpenMenu ==
    /\ phase = "Live"
    /\ menuOpen = FALSE
    /\ menuOpen' = TRUE
    /\ UNCHANGED <<parked, pending, held, requests, autosaveArmed,
                   autosaveSource, lastAutosave, phase>>

ResumeMenu ==
    /\ phase = "Live"
    /\ menuOpen = TRUE
    /\ menuOpen' = FALSE
    /\ IF held # "None"
       THEN
           /\ parked' = "Say"
           /\ held' = "None"
           /\ IF held = "Model"
              THEN autosaveArmed' = TRUE /\ autosaveSource' = "Model"
              ELSE UNCHANGED <<autosaveArmed, autosaveSource>>
       ELSE
           /\ UNCHANGED <<parked, held, autosaveArmed, autosaveSource>>
    /\ UNCHANGED <<pending, requests, lastAutosave, phase>>

WriteAutosave ==
    /\ phase = "Live"
    /\ autosaveArmed
    /\ autosaveArmed' = FALSE
    /\ autosaveSource' = "None"
    /\ lastAutosave' = autosaveSource
    /\ UNCHANGED <<parked, pending, held, menuOpen, requests, phase>>

(* A mid-flight load or restart: the restored position replaces the park and
   both in-flight and buffered answer state are cancelled. A restart also
   clears the pending autosave; a load leaves that flag alone. *)
Replace(clearsAutosave) ==
    /\ parked' = "None"
    /\ pending' = "None"
    /\ held' = "None"
    /\ requests' = 0
    /\ phase' = "Clean"
    /\ IF clearsAutosave
       THEN autosaveArmed' = FALSE /\ autosaveSource' = "None"
       ELSE UNCHANGED <<autosaveArmed, autosaveSource>>
    /\ UNCHANGED <<menuOpen, lastAutosave>>

Settle ==
    /\ phase = "Clean"
    /\ phase' = "Live"
    /\ UNCHANGED <<parked, pending, held, menuOpen, requests, autosaveArmed,
                   autosaveSource, lastAutosave>>

Next ==
    \/ ParkDecision
    \/ LeaveSay
    \/ SpawnRequest
    \/ \E ans \in {"Model", "Fallback"} : Complete(ans)
    \/ OpenMenu
    \/ ResumeMenu
    \/ WriteAutosave
    \/ \E clearsAutosave \in BOOLEAN : Replace(clearsAutosave)
    \/ Settle

Spec == Init /\ [][Next]_vars

TypeOK ==
    /\ parked \in Parked
    /\ pending \in PendingStates
    /\ held \in Buffered
    /\ menuOpen \in BOOLEAN
    /\ requests \in 0..1
    /\ autosaveArmed \in BOOLEAN
    /\ autosaveSource \in Triggers
    /\ lastAutosave \in Triggers
    /\ phase \in Phases

(* A load or restart replacement leaks neither an in-flight nor a held answer. *)
ReplacementClearsDecisions ==
    phase = "Clean" => pending = "None" /\ held = "None"

(* A buffered answer exists only while the menu is open and is never applied
   while it stays open: the runner remains parked on the decision. *)
HeldOnlyWhileMenuOpen ==
    held = "None" \/ menuOpen

HeldIsUnapplied ==
    held = "None" \/ (parked = "Decision" /\ pending = "None")

(* One shot: at most one request per park, so a failed call falls back once and
   is never retried. *)
SingleRequestPerPark ==
    pending = "InFlight" => requests = 1

(* The autosave is armed by a model answer only, never by the author fallback. *)
AutosaveOnlyFromModelAnswer ==
    /\ autosaveArmed => autosaveSource = "Model"
    /\ lastAutosave # "Fallback"

=============================================================================
