# From sim-track to render-cars: the ghost car

`CarDraw { ghost: true, .. }` is a car whose hubs are never posed (the original gives it only steering and spin, 0x4e1c00): x, y and z of the hubs and the suspension arms stay as the model file has them, not 3.1 and 3.3.
(`wheels[i].travel` is the authored height minus the tyre radius, so 3.1 gives the same height except for the last bit.) Headlights by the track's setting, no flames, brake and reverse lights off.
`livery` is the letter of the menu, not that of the player's car; a letter that the model does not have, or 0, means DEFAULT (section 12). `cut` is always set: the plugin does not interpolate the ghost. Opacity is the same in both views.
Delete this file when read.
