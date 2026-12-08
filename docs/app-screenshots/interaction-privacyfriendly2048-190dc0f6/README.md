# privacyfriendly2048 interaction verification at 190dc0f6

tap Start New Game → GameActivity LAUNCHES (Points/Record counters,
undo FAB, first tile). Required TWO runtime fixes:
1. startActivities must unwrap the intent ARRAY (androidx
   TaskStackBuilder passes parents+target; ovelo launches the target).
2. Nested-intent component unwrapping — TaskStackBuilder wraps intents
   so P_COMPONENT holds another Intent whose own component is real.
Remaining defect: board tiles stack vertically in a narrow column
instead of a 4x4 grid — measure-collapse leaf (parallel-owned).
