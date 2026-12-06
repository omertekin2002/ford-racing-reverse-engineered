/* In-memory layouts for the SHA-256-pinned Windows demo.
 * Fr3BodyRecord's named fields are byte-checked: the body loader 0x0051f8d0
 * stores generic_body_flag, open_top, both bumper_height values,
 * model_cd_factor, model_downforce_factor, the dimensions values and
 * object_3d_shape when it parses their tags, reads the name into +0x01, keeps
 * the INHERIT_TYPE parent at +0x18, links its MASS, AEROFOIL and
 * COLLISION_SPHERE elements at +0x20, +0x24 and +0x28, sets +0x44, +0x48 and
 * +0x70 when it creates the record, and adds each MASS element's first value
 * to the float32 at +0x44. The copy 0x00520090 copies copied_only_2c, which no
 * tag stores (BODY_FIELD_STORES, BODY_DISPATCH_ONLY, BODY_LIST_ELEMENTS,
 * BODY_MASS_SUM, BODY_RECORD, BODY_COPY and BODY_COPIED_ONLY in
 * scripts/text_database.py). Every Fr3BodyMassElement and
 * Fr3BodyCollisionSphere field is byte-checked: the MASS and COLLISION_SPHERE
 * handlers zero the element, store each value and constant, and link it
 * through next_address (BODY_LIST_ELEMENTS). Every Fr3BodyAerofoil field is
 * byte-checked: the AEROFOIL handler zeroes the element, stores the :TYPE
 * word's table index and each :POSITION number and 0, copies two of those runs
 * with movsd, writes derived_04 itself and derived_08..derived_14 through the
 * helper 0x0042b950, and links the element at the record's +0x24; the
 * INHERIT_TYPE copy writes every field of each element it copies
 * (BODY_AEROFOIL_ELEMENT and BODY_AEROFOIL_COPY). What the derived fields hold
 * is byte-checked instruction by instruction (BODY_AEROFOIL_ARITHMETIC): the
 * handler and the helpers 0x0042b690, 0x0042b830 and 0x0042b950 compute them
 * from the four :POSITION lines, and bodies.json gives each element's values
 * at x87 precision control 24, 53 and 64 bits. unmapped_* and padding_*
 * bytes are not byte-checked. The
 * names are analyst labels; no units or meaning are claimed for any body
 * value.
 * Every Fr3BrakeRecord field from +0x14 on is byte-checked: the brake loader
 * 0x00520820 stores brake_speed, both brake_radius values, both
 * brake_max_force values and additional_braking when it parses their tags,
 * and the copy 0x005209d0 that INHERIT_TYPE calls copies +0x14..+0x33,
 * including copied_only_18 and copied_only_24, which no tag stores
 * (BRAKE_FIELD_STORES, BRAKE_COPY and BRAKE_COPIED_ONLY in
 * scripts/text_database.py). The names are analyst labels; no units or
 * meaning are claimed for any brake value.
 * Fr3SetupRecord's named fields are byte-checked: the setup loader 0x00524130
 * reads the name into +0x00 and stores each *_first, *_second,
 * relaxation_length and brake_distribution float when it parses its tag
 * (SETUP_FIELD_STORES). GEARING_ARRAY stores its row count's low byte in
 * gearing_array_count_low_byte and each row's number in the slot its first
 * value i selects, +0x1c + 4 * (i + 1): gearing_array_slot_index_m1 for -1,
 * gearing_array_slot_index_0 for 0, and so on up to 8. SUSPENSION_NATURAL_LENGTH
 * stores its first and second values and the float32 of 1 / each
 * (SETUP_MAPPED_HANDLERS). MASS stores the index the enum reader returns for
 * its word in mass_word_index, its first number in mass_value_1 (+0x128), its
 * second, third and fourth in mass_value_2..mass_value_4 (+0x118..+0x120,
 * moved through stack slots) and 0 in mass_zero (SETUP_MAPPED_HANDLERS).
 * AEROFOIL_ANGLES stores its first value in aerofoil_angles_58 and its second
 * in aerofoil_angles_5c (SETUP_MAPPED_HANDLERS), then passes each, scaled, to
 * 0x00514140, which rewrites the matched body's FRONT_SPOILER and REAR_SPOILER
 * elements at +0x08..+0x14 and +0x38..+0x54 (SETUP_AEROFOIL_HELPERS). The copy
 * 0x00524700 that INHERIT_TYPE calls copies +0x14 and +0x18..+0x12f,
 * including each copied_only_* dword, which no tag writes (SETUP_COPY and
 * SETUP_COPIED_ONLY in scripts/text_database.py). padding_15 is written by
 * neither. The names are analyst labels, the mass_* ones only positions on
 * the MASS line; no units, physics, weight, position or front/rear meaning are
 * claimed for any setup value.
 * Every Fr3GearboxRecord field from +0x14 on is byte-checked: the gearbox
 * loader 0x00523220 stores each one when it parses its tag, and the copy
 * 0x00523470 that INHERIT_TYPE calls copies all nine; no parent address is
 * stored (GEARBOX_FIELD_STORES and GEARBOX_COPY in scripts/text_database.py).
 * Every Fr3EngineRecord field from +0x14 on is byte-checked: the engine loader
 * 0x005227f0 stores each one when it parses its tag, INHERIT_TYPE stores the
 * parent at +0x18, and the copy 0x00522c80 copies all of them but +0x18
 * (ENGINE_FIELD_STORES and ENGINE_COPY in scripts/text_database.py, sites in
 * analysis/selected/field-evidence.json). The field names are analyst labels;
 * derived_rpm (+0x2c, stored only under conditions) and inverse_turbo_mass
 * (+0xa4) are computed by the loader. Padding is not byte-checked.
 * Tyre layout was reconstructed here from loader 0x00523820 and accessors.
 * All address fields represent 32-bit game addresses, never native pointers.
 */
#ifndef FR3_DATABASE_LAYOUTS_H
#define FR3_DATABASE_LAYOUTS_H
#include <stddef.h>
#include <stdint.h>

typedef struct {
    char name[20];
    uint8_t location_type;
    uint8_t padding_15[3];
    uint32_t inherited_address;
    float fuel_cutoff;
    float engine_braking;
    float torque_modifier;
    float roughness;
    float derived_rpm;
    float max_rpm;
    float capacity;
    float tickover_rpm;
    float torque[18];
    float max_turbo_pressure;
    float flywheel_mass;
    float flywheel_radius;
    float accelerator_speed;
    uint8_t turbo_count;
    uint8_t cylinder_count;
    uint8_t padding_96[2];
    uint32_t aspiration_type;
    float max_airflow;
    float turbo_mass;
    float inverse_turbo_mass;
    float max_fuel_flow;
    float max_delta_fuel_flow;
} Fr3EngineRecord;

/* The address of an Fr3BodyAerofoil in the demo's 32-bit address space. */
typedef uint32_t Fr3BodyAerofoilAddress;

typedef struct {
    uint8_t generic_body_flag;
    char name[20];
    uint8_t padding_15[3];
    uint32_t inherited_address;
    uint8_t open_top;
    uint8_t padding_1d[3];
    uint32_t mass_list;
    Fr3BodyAerofoilAddress aerofoil_list;
    uint32_t collision_sphere_list;
    uint32_t copied_only_2c;
    float bumper_height_first;
    float bumper_height_second;
    uint32_t unmapped_38;
    float model_cd_factor;
    float model_downforce_factor;
    float mass_sum;
    uint32_t initial_48;
    float dimensions_first;
    float dimensions_second;
    float dimensions_third;
    uint32_t dimensions_cleared_58;
    char object_3d_shape[20];
    uint32_t flags_70;
    uint32_t unmapped_74;
} Fr3BodyRecord;

typedef struct {
    uint32_t kind_index;
    float second;
    float third;
    float fourth;
    uint32_t cleared_10;
    float first;
    uint32_t next_address;
} Fr3BodyMassElement;

typedef struct {
    float first;
    float second;
    float third;
    uint32_t cleared_0c;
    float fourth;
    uint32_t next_address;
} Fr3BodyCollisionSphere;

typedef struct {
    uint32_t kind_index;
    float derived_04;
    float derived_08;
    float derived_0c;
    float derived_10;
    uint32_t derived_14;
    float position1_copy_first;
    float position1_copy_second;
    float position1_copy_third;
    uint32_t position1_copy_cleared;
    float position2_copy_first;
    float position2_copy_second;
    float position2_copy_third;
    uint32_t position2_copy_cleared;
    float position1_first;
    float position1_second;
    float position1_third;
    uint32_t position1_cleared;
    float position2_first;
    float position2_second;
    float position2_third;
    uint32_t position2_cleared;
    float position3_first;
    float position3_second;
    float position3_third;
    uint32_t position3_cleared;
    float position4_first;
    float position4_second;
    float position4_third;
    uint32_t position4_cleared;
    Fr3BodyAerofoilAddress next_address;
} Fr3BodyAerofoil;

typedef struct {
    char name[20];
    uint8_t gearing_array_count_low_byte;
    uint8_t padding_15[3];
    float relaxation_length;
    float gearing_array_slot_index_m1;
    float gearing_array_slot_index_0;
    float gearing_array_slot_index_1;
    float gearing_array_slot_index_2;
    float gearing_array_slot_index_3;
    float gearing_array_slot_index_4;
    float gearing_array_slot_index_5;
    float gearing_array_slot_index_6;
    float gearing_array_slot_index_7;
    float gearing_array_slot_index_8;
    uint32_t copied_only_44;
    float brake_pad_friction_first;
    float brake_pad_friction_second;
    float brake_distribution;
    uint32_t copied_only_54;
    float aerofoil_angles_58;
    float aerofoil_angles_5c;
    uint32_t copied_only_60;
    float car_ground_clearance_first;
    float car_ground_clearance_second;
    uint32_t copied_only_6c;
    float anti_rollbar_stiffness_first;
    float anti_rollbar_stiffness_second;
    uint32_t copied_only_78;
    float anti_dive_stiffness_first;
    float anti_dive_stiffness_second;
    uint32_t copied_only_84;
    float suspension_moe_first;
    float suspension_moe_second;
    uint32_t copied_only_90;
    float suspension_damping_first;
    float suspension_damping_second;
    uint32_t copied_only_9c;
    float suspension_natural_length_first;
    float suspension_natural_length_second;
    uint32_t copied_only_a8;
    float suspension_natural_length_reciprocal_first;
    float suspension_natural_length_reciprocal_second;
    uint32_t copied_only_b4;
    float suspension_min_extension_first;
    float suspension_min_extension_second;
    uint32_t copied_only_c0;
    float suspension_max_extension_first;
    float suspension_max_extension_second;
    uint32_t copied_only_cc;
    float suspension_upper_tie_length_first;
    float suspension_upper_tie_length_second;
    uint32_t copied_only_d8;
    float suspension_lower_tie_length_first;
    float suspension_lower_tie_length_second;
    uint32_t copied_only_e4;
    float suspension_inner_tie_spacing_first;
    float suspension_inner_tie_spacing_second;
    uint32_t copied_only_f0;
    float suspension_outer_tie_spacing_first;
    float suspension_outer_tie_spacing_second;
    uint32_t copied_only_fc;
    float wheel_spacing_first;
    float wheel_spacing_second;
    uint32_t copied_only_108;
    float wheel_toe_in_first;
    float wheel_toe_in_second;
    uint32_t mass_word_index;
    float mass_value_2;
    float mass_value_3;
    float mass_value_4;
    uint32_t mass_zero;
    float mass_value_1;
    uint32_t copied_only_12c;
} Fr3SetupRecord;

typedef struct {
    char name[20];
    float brake_speed;
    uint32_t copied_only_18;
    float brake_radius_first;
    float brake_radius_second;
    uint32_t copied_only_24;
    float brake_max_force_first;
    float brake_max_force_second;
    float additional_braking;
} Fr3BrakeRecord;

typedef struct {
    char name[20];
    float clutch_speed;
    float clutch_max_power;
    float torque_shift;
    float drive_split;
    uint32_t transmission_type;
    uint32_t differential_type;
    uint32_t drive_type;
    uint8_t anti_wheelspin;
    uint8_t anti_wheelskid;
    uint8_t padding_32[2];
} Fr3GearboxRecord;

typedef struct {
    char name[20];
    uint32_t inherited_address;
    float road_grip_scaled;
    float offroad_grip_scaled;
    float wet_grip_percentage;
    float grip_depth;
    float radius;
    float patch_length;
    float width;
    float mass;
    float inverse_mass;
    float inverse_radius;
    float rolling_resistance;
    uint32_t longitudinal_table_address; /* 9 rows of 11 floats */
    uint32_t lateral_table_address;      /* 10 rows of 21 floats */
    uint32_t vertical_load_address;      /* 10 indexed floats */
    uint32_t camber_thrust_address;      /* 10 indexed floats */
    uint32_t sound_info_address;         /* 0x2d0-byte allocation */
} Fr3TyreRecord;

typedef struct {
    uint32_t unknown_first_words[15];
    float start_rpm[15];
    float values[15][10];
} Fr3TyreSoundInfo;

_Static_assert(sizeof(float) == 4, "Requires 32-bit floats");
_Static_assert(sizeof(Fr3EngineRecord) == 0xb0, "Engine record size");
_Static_assert(offsetof(Fr3EngineRecord, location_type) == 0x14, "LOCATION_TYPE byte");
_Static_assert(offsetof(Fr3EngineRecord, inherited_address) == 0x18, "Inherited address offset");
_Static_assert(offsetof(Fr3EngineRecord, fuel_cutoff) == 0x1c, "FUEL_CUTOFF");
_Static_assert(offsetof(Fr3EngineRecord, engine_braking) == 0x20, "ENGINE_BRAKING");
_Static_assert(offsetof(Fr3EngineRecord, torque_modifier) == 0x24, "TORQUE_MODIFIER");
_Static_assert(offsetof(Fr3EngineRecord, roughness) == 0x28, "ROUGHNESS");
_Static_assert(offsetof(Fr3EngineRecord, derived_rpm) == 0x2c, "TORQUE_ARRAY derived value");
_Static_assert(offsetof(Fr3EngineRecord, max_rpm) == 0x30, "MAX_RPM");
_Static_assert(offsetof(Fr3EngineRecord, capacity) == 0x34, "CAPACITY");
_Static_assert(offsetof(Fr3EngineRecord, tickover_rpm) == 0x38, "TICKOVER_RPM");
_Static_assert(offsetof(Fr3EngineRecord, torque) == 0x3c, "Torque array offset");
_Static_assert(sizeof(((Fr3EngineRecord *)0)->torque) == 0x48, "Torque array zero-fill and copy size");
_Static_assert(offsetof(Fr3EngineRecord, max_turbo_pressure) == 0x84, "Torque array end");
_Static_assert(offsetof(Fr3EngineRecord, flywheel_mass) == 0x88, "FLYWHEEL_MASS");
_Static_assert(offsetof(Fr3EngineRecord, flywheel_radius) == 0x8c, "FLYWHEEL_RADIUS");
_Static_assert(offsetof(Fr3EngineRecord, accelerator_speed) == 0x90, "ACCELERATOR_SPEED");
_Static_assert(offsetof(Fr3EngineRecord, turbo_count) == 0x94, "NUMBER_OF_TURBOS byte");
_Static_assert(offsetof(Fr3EngineRecord, cylinder_count) == 0x95, "NUMBER_OF_CYLINDERS byte");
_Static_assert(offsetof(Fr3EngineRecord, aspiration_type) == 0x98, "Aspiration offset");
_Static_assert(offsetof(Fr3EngineRecord, max_airflow) == 0x9c, "MAX_AIRFLOW");
_Static_assert(offsetof(Fr3EngineRecord, turbo_mass) == 0xa0, "TURBO_MASS");
_Static_assert(offsetof(Fr3EngineRecord, inverse_turbo_mass) == 0xa4, "TURBO_MASS derived reciprocal");
_Static_assert(offsetof(Fr3EngineRecord, max_fuel_flow) == 0xa8, "MAX_FUELFLOW");
_Static_assert(offsetof(Fr3EngineRecord, max_delta_fuel_flow) == 0xac, "MAX_DELTA_FUELFLOW, final engine field");
_Static_assert(sizeof(Fr3GearboxRecord) == 0x34, "Gearbox record size");
_Static_assert(offsetof(Fr3GearboxRecord, clutch_speed) == 0x14, "CLUTCH_SPEED");
_Static_assert(offsetof(Fr3GearboxRecord, clutch_max_power) == 0x18, "CLUTCH_MAX_POWER");
_Static_assert(offsetof(Fr3GearboxRecord, torque_shift) == 0x1c, "TORQUE_SHIFT");
_Static_assert(offsetof(Fr3GearboxRecord, drive_split) == 0x20, "DRIVE_SPLIT");
_Static_assert(offsetof(Fr3GearboxRecord, transmission_type) == 0x24, "TRANSMISSION_TYPE");
_Static_assert(offsetof(Fr3GearboxRecord, differential_type) == 0x28, "DIFF_TYPE");
_Static_assert(offsetof(Fr3GearboxRecord, drive_type) == 0x2c, "DRIVE_TYPE");
_Static_assert(offsetof(Fr3GearboxRecord, anti_wheelspin) == 0x30, "ANTI_WHEELSPIN byte");
_Static_assert(offsetof(Fr3GearboxRecord, anti_wheelskid) == 0x31, "ANTI_WHEELSKID byte, final gearbox field");
_Static_assert(sizeof(Fr3BodyRecord) == 0x78, "Body record size");
_Static_assert(offsetof(Fr3BodyRecord, generic_body_flag) == 0x00, "GENERIC_BODY_FLAG byte");
_Static_assert(offsetof(Fr3BodyRecord, name) == 0x01, "Body name, read into payload + 1");
_Static_assert(offsetof(Fr3BodyRecord, inherited_address) == 0x18, "INHERIT_TYPE parent address");
_Static_assert(offsetof(Fr3BodyRecord, open_top) == 0x1c, "OPEN_TOP byte");
_Static_assert(offsetof(Fr3BodyRecord, mass_list) == 0x20, "MASS links its elements here");
_Static_assert(offsetof(Fr3BodyRecord, aerofoil_list) == 0x24, "AEROFOIL links its elements here");
_Static_assert(offsetof(Fr3BodyRecord, collision_sphere_list) == 0x28, "COLLISION_SPHERE links its elements here");
_Static_assert(offsetof(Fr3BodyRecord, copied_only_2c) == 0x2c, "Copied, stored by no tag");
_Static_assert(offsetof(Fr3BodyRecord, bumper_height_first) == 0x30, "BUMPER_HEIGHT first value");
_Static_assert(offsetof(Fr3BodyRecord, bumper_height_second) == 0x34, "BUMPER_HEIGHT second value");
_Static_assert(offsetof(Fr3BodyRecord, model_cd_factor) == 0x3c, "MODEL_CD_FACTOR");
_Static_assert(offsetof(Fr3BodyRecord, model_downforce_factor) == 0x40, "MODEL_DOWNFORCE_FACTOR");
_Static_assert(offsetof(Fr3BodyRecord, mass_sum) == 0x44, "Zeroed at creation, each MASS first value added");
_Static_assert(offsetof(Fr3BodyRecord, initial_48) == 0x48, "0x3f800000 at creation");
_Static_assert(offsetof(Fr3BodyRecord, dimensions_first) == 0x4c, "DIMENSIONS first value");
_Static_assert(offsetof(Fr3BodyRecord, dimensions_second) == 0x50, "DIMENSIONS second value");
_Static_assert(offsetof(Fr3BodyRecord, dimensions_third) == 0x54, "DIMENSIONS third value");
_Static_assert(offsetof(Fr3BodyRecord, dimensions_cleared_58) == 0x58, "DIMENSIONS stores 0 here");
_Static_assert(offsetof(Fr3BodyRecord, object_3d_shape) == 0x5c, "OBJECT_3D_SHAPE name");
_Static_assert(offsetof(Fr3BodyRecord, flags_70) == 0x70, "Set at creation, copied by INHERIT_TYPE");
_Static_assert(sizeof(Fr3BodyMassElement) == 0x1c, "MASS element size");
_Static_assert(offsetof(Fr3BodyMassElement, kind_index) == 0x00, "MASS word's table index");
_Static_assert(offsetof(Fr3BodyMassElement, second) == 0x04, "MASS second number");
_Static_assert(offsetof(Fr3BodyMassElement, third) == 0x08, "MASS third number");
_Static_assert(offsetof(Fr3BodyMassElement, fourth) == 0x0c, "MASS fourth number");
_Static_assert(offsetof(Fr3BodyMassElement, cleared_10) == 0x10, "MASS stores 0 here");
_Static_assert(offsetof(Fr3BodyMassElement, first) == 0x14, "MASS first number");
_Static_assert(offsetof(Fr3BodyMassElement, next_address) == 0x18, "Previous head of the record's MASS list");
_Static_assert(sizeof(Fr3BodyCollisionSphere) == 0x18, "COLLISION_SPHERE element size");
_Static_assert(offsetof(Fr3BodyCollisionSphere, first) == 0x00, "COLLISION_SPHERE first number");
_Static_assert(offsetof(Fr3BodyCollisionSphere, second) == 0x04, "COLLISION_SPHERE second number");
_Static_assert(offsetof(Fr3BodyCollisionSphere, third) == 0x08, "COLLISION_SPHERE third number");
_Static_assert(offsetof(Fr3BodyCollisionSphere, cleared_0c) == 0x0c, "COLLISION_SPHERE stores 0 here");
_Static_assert(offsetof(Fr3BodyCollisionSphere, fourth) == 0x10, "COLLISION_SPHERE fourth number");
_Static_assert(offsetof(Fr3BodyCollisionSphere, next_address) == 0x14, "Next element of the COLLISION_SPHERE list");
_Static_assert(sizeof(Fr3BodyAerofoil) == 0x7c, "AEROFOIL element size");
_Static_assert(offsetof(Fr3BodyAerofoil, kind_index) == 0x00, "AEROFOIL :TYPE word's table index");
_Static_assert(offsetof(Fr3BodyAerofoil, derived_04) == 0x04, "Written twice by the handler (BODY_AEROFOIL_ARITHMETIC)");
_Static_assert(offsetof(Fr3BodyAerofoil, derived_08) == 0x08, "Written by 0x0042b950 (BODY_AEROFOIL_ARITHMETIC)");
_Static_assert(offsetof(Fr3BodyAerofoil, derived_0c) == 0x0c, "Written by 0x0042b950 (BODY_AEROFOIL_ARITHMETIC)");
_Static_assert(offsetof(Fr3BodyAerofoil, derived_10) == 0x10, "Written by 0x0042b950 (BODY_AEROFOIL_ARITHMETIC)");
_Static_assert(offsetof(Fr3BodyAerofoil, derived_14) == 0x14, "0, stored by 0x0042b950");
_Static_assert(offsetof(Fr3BodyAerofoil, position1_copy_first) == 0x18, "movsd copy of the first :POSITION run");
_Static_assert(offsetof(Fr3BodyAerofoil, position1_copy_second) == 0x1c, "movsd copy of the first :POSITION run");
_Static_assert(offsetof(Fr3BodyAerofoil, position1_copy_third) == 0x20, "movsd copy of the first :POSITION run");
_Static_assert(offsetof(Fr3BodyAerofoil, position1_copy_cleared) == 0x24, "movsd copy of a 0");
_Static_assert(offsetof(Fr3BodyAerofoil, position2_copy_first) == 0x28, "movsd copy of the second :POSITION run");
_Static_assert(offsetof(Fr3BodyAerofoil, position2_copy_second) == 0x2c, "movsd copy of the second :POSITION run");
_Static_assert(offsetof(Fr3BodyAerofoil, position2_copy_third) == 0x30, "movsd copy of the second :POSITION run");
_Static_assert(offsetof(Fr3BodyAerofoil, position2_copy_cleared) == 0x34, "movsd copy of a 0");
_Static_assert(offsetof(Fr3BodyAerofoil, position1_first) == 0x38, "AEROFOIL :POSITION 1 first number");
_Static_assert(offsetof(Fr3BodyAerofoil, position1_second) == 0x3c, "AEROFOIL :POSITION 1 second number");
_Static_assert(offsetof(Fr3BodyAerofoil, position1_third) == 0x40, "AEROFOIL :POSITION 1 third number");
_Static_assert(offsetof(Fr3BodyAerofoil, position1_cleared) == 0x44, "AEROFOIL stores 0 here");
_Static_assert(offsetof(Fr3BodyAerofoil, position2_first) == 0x48, "AEROFOIL :POSITION 2 first number");
_Static_assert(offsetof(Fr3BodyAerofoil, position2_second) == 0x4c, "AEROFOIL :POSITION 2 second number");
_Static_assert(offsetof(Fr3BodyAerofoil, position2_third) == 0x50, "AEROFOIL :POSITION 2 third number");
_Static_assert(offsetof(Fr3BodyAerofoil, position2_cleared) == 0x54, "AEROFOIL stores 0 here");
_Static_assert(offsetof(Fr3BodyAerofoil, position3_first) == 0x58, "AEROFOIL :POSITION 3 first number");
_Static_assert(offsetof(Fr3BodyAerofoil, position3_second) == 0x5c, "AEROFOIL :POSITION 3 second number");
_Static_assert(offsetof(Fr3BodyAerofoil, position3_third) == 0x60, "AEROFOIL :POSITION 3 third number");
_Static_assert(offsetof(Fr3BodyAerofoil, position3_cleared) == 0x64, "AEROFOIL stores 0 here");
_Static_assert(offsetof(Fr3BodyAerofoil, position4_first) == 0x68, "AEROFOIL :POSITION 4 first number");
_Static_assert(offsetof(Fr3BodyAerofoil, position4_second) == 0x6c, "AEROFOIL :POSITION 4 second number");
_Static_assert(offsetof(Fr3BodyAerofoil, position4_third) == 0x70, "AEROFOIL :POSITION 4 third number");
_Static_assert(offsetof(Fr3BodyAerofoil, position4_cleared) == 0x74, "AEROFOIL stores 0 here");
_Static_assert(offsetof(Fr3BodyAerofoil, next_address) == 0x78, "Previous head of the record's AEROFOIL list");
_Static_assert(sizeof(Fr3SetupRecord) == 0x130, "Setup record size");
_Static_assert(offsetof(Fr3SetupRecord, name) == 0x00, "CAR_TYPE name");
_Static_assert(offsetof(Fr3SetupRecord, gearing_array_count_low_byte) == 0x14, "GEARING_ARRAY row count, low byte");
_Static_assert(offsetof(Fr3SetupRecord, relaxation_length) == 0x18, "RELAXATION_LENGTH");
_Static_assert(offsetof(Fr3SetupRecord, gearing_array_slot_index_m1) == 0x1c, "GEARING_ARRAY slot for row index -1");
_Static_assert(offsetof(Fr3SetupRecord, gearing_array_slot_index_0) == 0x20, "GEARING_ARRAY slot for row index 0");
_Static_assert(offsetof(Fr3SetupRecord, gearing_array_slot_index_1) == 0x24, "GEARING_ARRAY slot for row index 1");
_Static_assert(offsetof(Fr3SetupRecord, gearing_array_slot_index_2) == 0x28, "GEARING_ARRAY slot for row index 2");
_Static_assert(offsetof(Fr3SetupRecord, gearing_array_slot_index_3) == 0x2c, "GEARING_ARRAY slot for row index 3");
_Static_assert(offsetof(Fr3SetupRecord, gearing_array_slot_index_4) == 0x30, "GEARING_ARRAY slot for row index 4");
_Static_assert(offsetof(Fr3SetupRecord, gearing_array_slot_index_5) == 0x34, "GEARING_ARRAY slot for row index 5");
_Static_assert(offsetof(Fr3SetupRecord, gearing_array_slot_index_6) == 0x38, "GEARING_ARRAY slot for row index 6");
_Static_assert(offsetof(Fr3SetupRecord, gearing_array_slot_index_7) == 0x3c, "GEARING_ARRAY slot for row index 7");
_Static_assert(offsetof(Fr3SetupRecord, gearing_array_slot_index_8) == 0x40, "GEARING_ARRAY slot for row index 8");
_Static_assert(offsetof(Fr3SetupRecord, copied_only_44) == 0x44, "Copied, written by no tag");
_Static_assert(offsetof(Fr3SetupRecord, brake_pad_friction_first) == 0x48, "BRAKE_PAD_FRICTION first value");
_Static_assert(offsetof(Fr3SetupRecord, brake_pad_friction_second) == 0x4c, "BRAKE_PAD_FRICTION second value");
_Static_assert(offsetof(Fr3SetupRecord, brake_distribution) == 0x50, "BRAKE_DISTRIBUTION");
_Static_assert(offsetof(Fr3SetupRecord, copied_only_54) == 0x54, "Copied, written by no tag");
_Static_assert(offsetof(Fr3SetupRecord, aerofoil_angles_58) == 0x58, "AEROFOIL_ANGLES first value");
_Static_assert(offsetof(Fr3SetupRecord, aerofoil_angles_5c) == 0x5c, "AEROFOIL_ANGLES second value");
_Static_assert(offsetof(Fr3SetupRecord, copied_only_60) == 0x60, "Copied, written by no tag");
_Static_assert(offsetof(Fr3SetupRecord, car_ground_clearance_first) == 0x64, "CAR_GROUND_CLEARANCE first value");
_Static_assert(offsetof(Fr3SetupRecord, car_ground_clearance_second) == 0x68, "CAR_GROUND_CLEARANCE second value");
_Static_assert(offsetof(Fr3SetupRecord, copied_only_6c) == 0x6c, "Copied, written by no tag");
_Static_assert(offsetof(Fr3SetupRecord, anti_rollbar_stiffness_first) == 0x70, "ANTI_ROLLBAR_STIFFNESS first value");
_Static_assert(offsetof(Fr3SetupRecord, anti_rollbar_stiffness_second) == 0x74, "ANTI_ROLLBAR_STIFFNESS second value");
_Static_assert(offsetof(Fr3SetupRecord, copied_only_78) == 0x78, "Copied, written by no tag");
_Static_assert(offsetof(Fr3SetupRecord, anti_dive_stiffness_first) == 0x7c, "ANTI_DIVE_STIFFNESS first value");
_Static_assert(offsetof(Fr3SetupRecord, anti_dive_stiffness_second) == 0x80, "ANTI_DIVE_STIFFNESS second value");
_Static_assert(offsetof(Fr3SetupRecord, copied_only_84) == 0x84, "Copied, written by no tag");
_Static_assert(offsetof(Fr3SetupRecord, suspension_moe_first) == 0x88, "SUSPENSION_MOE first value");
_Static_assert(offsetof(Fr3SetupRecord, suspension_moe_second) == 0x8c, "SUSPENSION_MOE second value");
_Static_assert(offsetof(Fr3SetupRecord, copied_only_90) == 0x90, "Copied, written by no tag");
_Static_assert(offsetof(Fr3SetupRecord, suspension_damping_first) == 0x94, "SUSPENSION_DAMPING first value");
_Static_assert(offsetof(Fr3SetupRecord, suspension_damping_second) == 0x98, "SUSPENSION_DAMPING second value");
_Static_assert(offsetof(Fr3SetupRecord, copied_only_9c) == 0x9c, "Copied, written by no tag");
_Static_assert(offsetof(Fr3SetupRecord, suspension_natural_length_first) == 0xa0, "SUSPENSION_NATURAL_LENGTH first value");
_Static_assert(offsetof(Fr3SetupRecord, suspension_natural_length_second) == 0xa4, "SUSPENSION_NATURAL_LENGTH second value");
_Static_assert(offsetof(Fr3SetupRecord, copied_only_a8) == 0xa8, "Copied, written by no tag");
_Static_assert(offsetof(Fr3SetupRecord, suspension_natural_length_reciprocal_first) == 0xac, "SUSPENSION_NATURAL_LENGTH float32 of 1 / first value");
_Static_assert(offsetof(Fr3SetupRecord, suspension_natural_length_reciprocal_second) == 0xb0, "SUSPENSION_NATURAL_LENGTH float32 of 1 / second value");
_Static_assert(offsetof(Fr3SetupRecord, copied_only_b4) == 0xb4, "Copied, written by no tag");
_Static_assert(offsetof(Fr3SetupRecord, suspension_min_extension_first) == 0xb8, "SUSPENSION_MIN_EXTENSION first value");
_Static_assert(offsetof(Fr3SetupRecord, suspension_min_extension_second) == 0xbc, "SUSPENSION_MIN_EXTENSION second value");
_Static_assert(offsetof(Fr3SetupRecord, copied_only_c0) == 0xc0, "Copied, written by no tag");
_Static_assert(offsetof(Fr3SetupRecord, suspension_max_extension_first) == 0xc4, "SUSPENSION_MAX_EXTENSION first value");
_Static_assert(offsetof(Fr3SetupRecord, suspension_max_extension_second) == 0xc8, "SUSPENSION_MAX_EXTENSION second value");
_Static_assert(offsetof(Fr3SetupRecord, copied_only_cc) == 0xcc, "Copied, written by no tag");
_Static_assert(offsetof(Fr3SetupRecord, suspension_upper_tie_length_first) == 0xd0, "SUSPENSION_UPPER_TIE_LENGTH first value");
_Static_assert(offsetof(Fr3SetupRecord, suspension_upper_tie_length_second) == 0xd4, "SUSPENSION_UPPER_TIE_LENGTH second value");
_Static_assert(offsetof(Fr3SetupRecord, copied_only_d8) == 0xd8, "Copied, written by no tag");
_Static_assert(offsetof(Fr3SetupRecord, suspension_lower_tie_length_first) == 0xdc, "SUSPENSION_LOWER_TIE_LENGTH first value");
_Static_assert(offsetof(Fr3SetupRecord, suspension_lower_tie_length_second) == 0xe0, "SUSPENSION_LOWER_TIE_LENGTH second value");
_Static_assert(offsetof(Fr3SetupRecord, copied_only_e4) == 0xe4, "Copied, written by no tag");
_Static_assert(offsetof(Fr3SetupRecord, suspension_inner_tie_spacing_first) == 0xe8, "SUSPENSION_INNER_TIE_SPACING first value");
_Static_assert(offsetof(Fr3SetupRecord, suspension_inner_tie_spacing_second) == 0xec, "SUSPENSION_INNER_TIE_SPACING second value");
_Static_assert(offsetof(Fr3SetupRecord, copied_only_f0) == 0xf0, "Copied, written by no tag");
_Static_assert(offsetof(Fr3SetupRecord, suspension_outer_tie_spacing_first) == 0xf4, "SUSPENSION_OUTER_TIE_SPACING first value");
_Static_assert(offsetof(Fr3SetupRecord, suspension_outer_tie_spacing_second) == 0xf8, "SUSPENSION_OUTER_TIE_SPACING second value");
_Static_assert(offsetof(Fr3SetupRecord, copied_only_fc) == 0xfc, "Copied, written by no tag");
_Static_assert(offsetof(Fr3SetupRecord, wheel_spacing_first) == 0x100, "WHEEL_SPACING first value");
_Static_assert(offsetof(Fr3SetupRecord, wheel_spacing_second) == 0x104, "WHEEL_SPACING second value");
_Static_assert(offsetof(Fr3SetupRecord, copied_only_108) == 0x108, "Copied, written by no tag");
_Static_assert(offsetof(Fr3SetupRecord, wheel_toe_in_first) == 0x10c, "WHEEL_TOE_IN first value");
_Static_assert(offsetof(Fr3SetupRecord, wheel_toe_in_second) == 0x110, "WHEEL_TOE_IN second value");
_Static_assert(offsetof(Fr3SetupRecord, mass_word_index) == 0x114, "MASS word's BODY_MASS_KINDS index");
_Static_assert(offsetof(Fr3SetupRecord, mass_value_2) == 0x118, "MASS second number");
_Static_assert(offsetof(Fr3SetupRecord, mass_value_3) == 0x11c, "MASS third number");
_Static_assert(offsetof(Fr3SetupRecord, mass_value_4) == 0x120, "MASS fourth number");
_Static_assert(offsetof(Fr3SetupRecord, mass_zero) == 0x124, "MASS constant 0");
_Static_assert(offsetof(Fr3SetupRecord, mass_value_1) == 0x128, "MASS first number");
_Static_assert(offsetof(Fr3SetupRecord, copied_only_12c) == 0x12c, "Copied, written by no tag");
_Static_assert(sizeof(Fr3BrakeRecord) == 0x34, "Brake record size");
_Static_assert(offsetof(Fr3BrakeRecord, brake_speed) == 0x14, "BRAKE_SPEED");
_Static_assert(offsetof(Fr3BrakeRecord, copied_only_18) == 0x18, "Copied, stored by no tag");
_Static_assert(offsetof(Fr3BrakeRecord, brake_radius_first) == 0x1c, "BRAKE_RADIUS first value");
_Static_assert(offsetof(Fr3BrakeRecord, brake_radius_second) == 0x20, "BRAKE_RADIUS second value");
_Static_assert(offsetof(Fr3BrakeRecord, copied_only_24) == 0x24, "Copied, stored by no tag");
_Static_assert(offsetof(Fr3BrakeRecord, brake_max_force_first) == 0x28, "BRAKE_MAX_FORCE first value");
_Static_assert(offsetof(Fr3BrakeRecord, brake_max_force_second) == 0x2c, "BRAKE_MAX_FORCE second value");
_Static_assert(offsetof(Fr3BrakeRecord, additional_braking) == 0x30, "ADDITIONAL_BRAKING, final brake field");
_Static_assert(sizeof(Fr3TyreRecord) == 0x58, "Tyre record size");
_Static_assert(offsetof(Fr3TyreRecord, inherited_address) == 0x14, "Tyre inherited address");
_Static_assert(offsetof(Fr3TyreRecord, radius) == 0x28, "Tyre radius offset");
_Static_assert(offsetof(Fr3TyreRecord, inverse_mass) == 0x38, "Tyre inverse mass");
_Static_assert(offsetof(Fr3TyreRecord, longitudinal_table_address) == 0x44, "Longitudinal table address");
_Static_assert(offsetof(Fr3TyreRecord, sound_info_address) == 0x54, "Sound table address");
_Static_assert(sizeof(Fr3TyreSoundInfo) == 0x2d0, "Tyre sound allocation");
_Static_assert(offsetof(Fr3TyreSoundInfo, start_rpm) == 0x3c, "Sound START_RPM table");
_Static_assert(offsetof(Fr3TyreSoundInfo, values) == 0x78, "Sound value table");
#endif
