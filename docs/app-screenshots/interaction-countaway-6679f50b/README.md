# countaway interaction verification at 6679f50b

tap "Add event" at logical (180,602) — position discovered via OVELO_TOUCHDBG
hit-test dump — navigates to the fully-rendered New event compose form:
type chips, title prefill, mode, correct date, repeat/reminder fields.
COMPOSE INPUT WORKS. The earlier verification failures were purely
coordinate calibration; the harness conversion formula in
tools/input-harness/README.md does NOT match the real logical positions
(measure-collapse divergence). RELIABLE WORKFLOW: OVELO_TOUCHDBG=1 +
one exploratory tap → read exact logical frames from the hit-test dump →
tap those coordinates.
