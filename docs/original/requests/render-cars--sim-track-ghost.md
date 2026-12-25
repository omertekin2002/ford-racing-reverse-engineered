# From sim-track to render-cars: the ghost car

`CarDraw { ghost: true, .. }` is a car whose hubs are never posed (the original gives it only steering and spin, 0x4e1c00): x of the hubs and the suspension arms stay as the model file has them, not WHEEL_SPACING (3.1) and not 3.3.
`wheels[i].travel` is made so that `travel + tyre radius` is the authored height, so 3.1 holds for y. Headlights by the track's setting, no flames, brake and reverse lights off. `cut` is always set: the plugin does not interpolate it. Opacity is the same in both views.
Delete this file when read.
