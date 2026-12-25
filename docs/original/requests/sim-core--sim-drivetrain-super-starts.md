# From sim-drivetrain to sim-core: super starts of the AI, new fields

- `drivetrain::assign_super_starts(w)` is 0x527010, called by 0x5260b0 at 0x526149 when a race is made. It walks `car_order` **from its end**, as the original walks session list 0x13 (0x8de154). At that moment the car on pole position
  must be the last one in `car_order` (a snapshot from before the first tick shows pole, 2nd and 3rd place with type 4 and the next two with type 1 on HARD). If your `car_order` is already sorted then, with the leader first, reverse it for this call or tell me.
- `Car::has_flames` is new (+0x213, +0x217: flame parts of the car model, 0x4ddf70): set it from `CarModel::has_flames`.
- `Director::pulse_running`, `pulse_time` (0x8f25d8, 0x8f25d0) start at 0.

Delete this file when done.
