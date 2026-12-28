------------------------ MODULE SessionTransitionOwnership ------------------------
(******************************************************************************)
(* Bounded safety model of live-session transition ownership (ADR 0012).       *)
(*                                                                            *)
(* The model covers SessionTransitions with its typed load origins            *)
(* (LoadOrigin::Menu and LoadOrigin::DevShortcut), LoadOutcome,               *)
(* RestartOutcome, New Game and the Title-to-Play live resume:                *)
(*   - a refused or missing load never mutates the active session, the        *)
(*     in-flight PendingDecision, the HeldDecision, the comfort clocks, the    *)
(*     replay request or the Notice;                                          *)
(*   - a refused restart leaves the old session untouched for the same reason;*)
(*   - every accepted replacement (loaded slot, restarted scene, New Game)    *)
(*     clears PendingDecision and HeldDecision, resets the skip and auto      *)
(*     comfort clocks and requests presentation replay;                       *)
(*   - the Title-to-Play resume is not a replacement: it preserves the        *)
(*     session, pending and held decisions and the remaining auto dwell, and  *)
(*     only disarms the seen/force skip machine.                              *)
(******************************************************************************)

EXTENDS Naturals

SlotStates == {"Absent", "Corrupt", "Valid", "Foreign"}
Origins == {"Menu", "DevShortcut"}
ActiveStates == {"None", "Live"}
PendingStates == {"None", "InFlight"}
HeldStates == {"None", "Held"}
Clocks == {"Off", "On"}
NoticeStates == {"None", "Shown"}
Outcomes == {"None", "Missing", "Refused", "Loaded", "Restarted"}

VARIABLES
    slot,             (* what the targeted slot file holds right now *)
    active,           (* the active live session *)
    pendingDecision,  (* PendingDecision *)
    heldDecision,     (* HeldDecision *)
    skipClock,        (* the seen/force skip comfort clock *)
    autoClock,        (* the auto dwell comfort clock *)
    replay,           (* presentation replay requested *)
    notice,           (* the one Notice *)
    menuOpen,         (* the pause surface is open *)
    lastOutcome,      (* the outcome of the latest transition, or "None" *)
    justReplaced,     (* the last transition was an accepted replacement *)
    justResumed,      (* the last transition was the Title-to-Play resume *)
    before,           (* session-state snapshot recorded at a refusal *)
    resumed           (* session-state snapshot recorded at a resume *)

vars == <<slot, active, pendingDecision, heldDecision, skipClock, autoClock,
          replay, notice, menuOpen, lastOutcome, justReplaced, justResumed,
          before, resumed>>

(* The observable session state a refused or missing load must leave untouched. *)
SessionState ==
    [fActive |-> active,
     fPending |-> pendingDecision,
     fHeld |-> heldDecision,
     fSkip |-> skipClock,
     fAuto |-> autoClock,
     fReplay |-> replay,
     fNotice |-> notice]

(* What the Title-to-Play resume must preserve, plus its one disarm. *)
ResumeState ==
    [fActive |-> active,
     fPending |-> pendingDecision,
     fHeld |-> heldDecision,
     fAuto |-> autoClock]

InitSession ==
    [fActive |-> "Live",
     fPending |-> "InFlight",
     fHeld |-> "None",
     fSkip |-> "On",
     fAuto |-> "On",
     fReplay |-> FALSE,
     fNotice |-> "Shown"]

InitResumed ==
    [fActive |-> "None",
     fPending |-> "None",
     fHeld |-> "None",
     fAuto |-> "Off"]

Init ==
    /\ slot = "Valid"
    /\ active = "Live"
    /\ pendingDecision = "InFlight"
    /\ heldDecision = "None"
    /\ skipClock = "On"
    /\ autoClock = "On"
    /\ replay = FALSE
    /\ notice = "Shown"
    /\ menuOpen = FALSE
    /\ lastOutcome = "None"
    /\ justReplaced = FALSE
    /\ justResumed = FALSE
    /\ before = InitSession
    /\ resumed = InitResumed

(* The load-stage outcome for one slot state and one typed origin. *)
ClassifyLoad(s, origin) ==
    IF s = "Valid" THEN "Loaded"
    ELSE IF s = "Absent"
         THEN IF origin = "DevShortcut" THEN "Missing" ELSE "Refused"
    ELSE "Refused"

(* The single accepted-replacement cleanup every replacement recipe shares. *)
RecordReplacement(outcome) ==
    /\ active' = "Live"
    /\ pendingDecision' = "None"
    /\ heldDecision' = "None"
    /\ skipClock' = "Off"
    /\ autoClock' = "Off"
    /\ replay' = TRUE
    /\ justReplaced' = TRUE
    /\ lastOutcome' = outcome

Load(origin) ==
    /\ ~justReplaced /\ ~justResumed
    /\ ClassifyLoad(slot, origin) = "Loaded"
    /\ RecordReplacement("Loaded")
    /\ UNCHANGED <<menuOpen, notice, slot, justResumed, before, resumed>>

LoadRefused(origin) ==
    /\ ~justReplaced /\ ~justResumed
    /\ ClassifyLoad(slot, origin) # "Loaded"
    /\ before' = SessionState
    /\ lastOutcome' = ClassifyLoad(slot, origin)
    /\ UNCHANGED <<slot, active, pendingDecision, heldDecision, skipClock,
                   autoClock, replay, notice, menuOpen, justReplaced,
                   justResumed, resumed>>

RestartAccepted ==
    /\ ~justReplaced /\ ~justResumed
    /\ RecordReplacement("Restarted")
    /\ notice' = "None"
    /\ UNCHANGED <<menuOpen, slot, justResumed, before, resumed>>

RestartRefused ==
    /\ ~justReplaced /\ ~justResumed
    /\ before' = SessionState
    /\ lastOutcome' = "Refused"
    /\ UNCHANGED <<slot, active, pendingDecision, heldDecision, skipClock,
                   autoClock, replay, notice, menuOpen, justReplaced,
                   justResumed, resumed>>

NewGame ==
    /\ ~justReplaced /\ ~justResumed
    /\ RecordReplacement("None")
    /\ notice' = "None"
    /\ UNCHANGED <<menuOpen, slot, justResumed, before, resumed>>

ResumeLiveEntry ==
    /\ ~justReplaced /\ ~justResumed
    /\ active = "Live"
    /\ resumed' = ResumeState
    /\ skipClock' = "Off"
    /\ justResumed' = TRUE
    /\ lastOutcome' = "None"
    /\ UNCHANGED <<slot, active, pendingDecision, heldDecision, autoClock,
                   replay, notice, menuOpen, justReplaced, before>>

SetClocks(clock) ==
    /\ ~justReplaced /\ ~justResumed
    /\ clock \in Clocks
    /\ skipClock' = clock
    /\ autoClock' = clock
    /\ lastOutcome' = "None"
    /\ UNCHANGED <<slot, active, pendingDecision, heldDecision, replay,
                   notice, menuOpen, justReplaced, justResumed, before,
                   resumed>>

SetSlot(kind) ==
    /\ ~justReplaced /\ ~justResumed
    /\ kind \in SlotStates
    /\ slot' = kind
    /\ lastOutcome' = "None"
    /\ UNCHANGED <<active, pendingDecision, heldDecision, skipClock, autoClock,
                   replay, notice, menuOpen, justReplaced, justResumed, before,
                   resumed>>

SpawnDecision ==
    /\ ~justReplaced /\ ~justResumed
    /\ active = "Live"
    /\ pendingDecision = "None"
    /\ heldDecision = "None"
    /\ pendingDecision' = "InFlight"
    /\ lastOutcome' = "None"
    /\ UNCHANGED <<slot, active, heldDecision, skipClock, autoClock, replay,
                   notice, menuOpen, justReplaced, justResumed, before,
                   resumed>>

OpenMenu ==
    /\ ~justReplaced /\ ~justResumed
    /\ ~menuOpen
    /\ menuOpen' = TRUE
    /\ lastOutcome' = "None"
    /\ UNCHANGED <<slot, active, pendingDecision, heldDecision, skipClock,
                   autoClock, replay, notice, justReplaced, justResumed,
                   before, resumed>>

CloseMenu ==
    /\ ~justReplaced /\ ~justResumed
    /\ menuOpen
    /\ menuOpen' = FALSE
    /\ heldDecision' = "None"
    /\ lastOutcome' = "None"
    /\ UNCHANGED <<slot, active, pendingDecision, skipClock, autoClock,
                   replay, notice, justReplaced, justResumed, before, resumed>>

CompleteToHeld ==
    /\ ~justReplaced /\ ~justResumed
    /\ pendingDecision = "InFlight"
    /\ menuOpen
    /\ pendingDecision' = "None"
    /\ heldDecision' = "Held"
    /\ lastOutcome' = "None"
    /\ UNCHANGED <<slot, active, skipClock, autoClock, replay, notice,
                   menuOpen, justReplaced, justResumed, before, resumed>>

Settle ==
    /\ justReplaced \/ justResumed
    /\ justReplaced' = FALSE
    /\ justResumed' = FALSE
    /\ UNCHANGED <<slot, active, pendingDecision, heldDecision, skipClock,
                   autoClock, replay, notice, menuOpen, lastOutcome, before,
                   resumed>>

Next ==
    \/ \E origin \in Origins : Load(origin)
    \/ \E origin \in Origins : LoadRefused(origin)
    \/ RestartAccepted
    \/ RestartRefused
    \/ NewGame
    \/ ResumeLiveEntry
    \/ \E clock \in Clocks : SetClocks(clock)
    \/ \E kind \in SlotStates : SetSlot(kind)
    \/ SpawnDecision
    \/ OpenMenu
    \/ CloseMenu
    \/ CompleteToHeld
    \/ Settle

Spec == Init /\ [][Next]_vars

TypeOK ==
    /\ slot \in SlotStates
    /\ active \in ActiveStates
    /\ pendingDecision \in PendingStates
    /\ heldDecision \in HeldStates
    /\ skipClock \in Clocks
    /\ autoClock \in Clocks
    /\ replay \in BOOLEAN
    /\ notice \in NoticeStates
    /\ menuOpen \in BOOLEAN
    /\ lastOutcome \in Outcomes
    /\ justReplaced \in BOOLEAN
    /\ justResumed \in BOOLEAN

(* A refused or missing load and a refused restart leave every observable piece
   of the active session, pending/held decision, clocks, replay and Notice
   exactly as they were. *)
RefusedNeverMutates ==
    lastOutcome \in {"Refused", "Missing"} => SessionState = before

(* Every accepted replacement clears PendingDecision and HeldDecision, resets
   both comfort clocks and requests presentation replay. *)
AcceptedReplacementClearsSession ==
    justReplaced =>
        /\ pendingDecision = "None"
        /\ heldDecision = "None"
        /\ skipClock = "Off"
        /\ autoClock = "Off"
        /\ replay = TRUE

(* The Title-to-Play resume is not a replacement: the session, pending and
   held decisions and the remaining auto dwell survive, and only skip disarms. *)
ResumePreservesSession ==
    justResumed =>
        /\ active = resumed.fActive
        /\ pendingDecision = resumed.fPending
        /\ heldDecision = resumed.fHeld
        /\ autoClock = resumed.fAuto
        /\ skipClock = "Off"

HeldOnlyWhileMenuOpen ==
    heldDecision = "Held" => menuOpen

=============================================================================
