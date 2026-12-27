#!/usr/bin/env python3
"""Write a save file from nothing but the tables of docs/original/save-profile.md (names, sizes, indices; no exe, no snapshot).
usage: save-profile_build.py IN OUT   rebuilds IN's values into OUT (must be equal except the 20 ignored header bytes); importable: chunks(), build(values)"""

import struct
import sys

DP = "driver_profiles [profile_index]."
DR = DP + "driver_rating_data."


def chunks(tracks=125, cars=148, cups=14, modes=11):
    o = [
        ("&game_settings." + n, 4, 0)
        for n in (
            "current_driver_profile",
            "screen_mode_type",
            "screen_position_offset_x",
            "screen_position_offset_y",
        )
    ]
    for s in range(3):

        def a(n, z=4, i=s):
            return o.append((n, z, i))

        def f(*n, a=a):
            return [a("&" + DP + x) for x in n]

        a("&" + DP + "item_used_before", 20)
        a("&" + DP + "cheat_flag", 1)
        a("&" + DP + "multiplayer_catchup_flag", 1)
        f("mirror_enabled", "autosave_enabled", "track_map_enabled")
        a(DP + "name", 64)
        a(DP + "high_score_name", 64)
        f("music_group_type")
        a("&" + DP + "soundtrack_name", 64)
        f(
            "skill_level",
            "best_drifting_distance",
            "best_wheel_spin_time",
            "best_air_distance",
        )
        a(DR + "competition_results", 4 * (cups + 1))
        a(DR + "challenge_results", 4 * cars)
        for x in ("num_challenges", "num_competitions", "points", "driver_rating"):
            a("&" + DR + x)
        a("&" + DR + "online_position_wins", 12)
        a("&" + DR + "online_ranking_points")
        f(
            "speed_units",
            "audio_output_type",
            "driving_model",
            "model_traction_control_enabled",
            "model_anti_lock_brakes_enabled",
            "model_automatic_gearbox_enabled",
        )
        a(DP + "high_score_database", 800 * tracks)
        for p in range(2):
            for x in (
                "default_camera",
                "combine_pedal_axis",
                "controller_vibration",
                "force_feedback_enabled",
                "joystick_deadzone",
                "joystick_linearity",
                "steering_wheel_deadzone",
                "steering_wheel_linearity",
                "force_feedback_strength",
                "model_pressure_sensitive_button_enabled",
                "controller_mapping_type",
                "controller_type",
                "device_guid",
            ):
                a(
                    "&" + DP + x + " [player_index]",
                    16 if x == "device_guid" else 4,
                    3 * s + 4 + p,
                )
        for v in range(6):
            a("&" + DP + "volumes [volume_type_index]", 4, 6 * s + 7 + v)
        a("user_defined_mapping_count [driver_profile_index]", 8)
        a("user_defined_controls_array [driver_profile_index]", 10000)
        for x in (
            "setup_valid",
            "current_stage",
            "player_car_id",
            "player_car_livery",
            "current_comp_id",
        ):
            a("&competition [driver_profile_index]." + x)
        a("competition [driver_profile_index].positions", 144)
    return o + [
        ("unlocking_item->unlocking_array", z, i + 1)
        for i, z in enumerate(
            (
                cars,
                cars,
                cups + 1,
                cups + 1,
                modes + 1,
                cars,
                12,
                11,
                8,
                cars,
                tracks,
                5,
            )
        )
    ]


def ident(n, z, i):
    b = n.encode()
    v = (sum(c * (k + 1) for k, c in enumerate(b)) - (i + 1) * z * len(b)) & 0xFFFFFFFF
    return v - (v >> 31 << 32)


def digest(C):
    return (
        sum(
            z * len(n) + (sum(n.encode()) if k & 1 else -sum(n.encode()))
            for k, (n, z, i) in enumerate(C)
        )
        & 0xFFFFFFFF
    )


def build(values):
    C = chunks()
    b = b""
    for (n, z, i), v in zip(C, values, strict=True):
        assert len(v) == z, n
        b += struct.pack("<iI", ident(n, z, i), z) + v
    return struct.pack("<7I", len(b) + 28, 0x20000, 8, 0, 0, 0, digest(C)) + b


def values(data):
    o = 28
    v = []
    for n, z, i in chunks():
        assert struct.unpack("<iI", data[o : o + 8]) == (ident(n, z, i), z), n
        v.append(data[o + 8 : o + 8 + z])
        o += 8 + z
    assert o == len(data)
    return v


if __name__ == "__main__":
    d = open(sys.argv[1], "rb").read()
    x = build(values(d))
    open(sys.argv[2], "wb").write(x)
    print(
        len(x),
        "bytes, hash",
        hex(digest(chunks())),
        "equal but for bytes 4..23:",
        x[:4] + x[24:] == d[:4] + d[24:],
    )
