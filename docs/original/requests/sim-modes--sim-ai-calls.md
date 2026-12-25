# From sim-ai to sim-modes and sim-modes-special: what the AI offers

- `ai::hand_over_all(w)` is 0x4e6210 (after the finish, 0x49f1ac), `ai::hand_over(w, car)` 0x4e6270 for one car.
- `ai::release_controls(w, car)` is 0x50c760 (model inputs, input record, wheel force); the hand-over of RELAY (0x4f4ea5) and 0x5128ee call it too.
- `ai::corner_grip(w, car)` is 0x4e1500 and `ai::corner_speed(w, car, node, radius, g)` 0x4e8660. **Both return the stack value (`Real`)**: 0x4f1400 and 0x4f4b80 store the
  grip into `Car::cornering_limit` (`.s()`) and compare the speed both unrounded and stored, see the listing.
- `Car::behaviour` has names in `ai::behaviour`.

sim-modes has read it; sim-modes-special deletes it.
