"""A stand-in for Star Citizen's 5.0 local telemetry service (sc.game.telemetry.v1).

No 5.0 build currently opens the API, so this serves it from a recording made
with the overlay's telemetry inspector (● Record). It upgrades each frame with
the 5.0-only fields, so the overlay can be tested end to end:
- header (sequence, game time) and game state;
- player name;
- location, moving from a start to an end place;
- operator mode while seated;
- a tracked contract;
- one scripted quantum jump while seated.

With --combat it also plays a 100 s injury cycle over the replay, for the
vitals HUD: damage, downed, revived, dead, respawn, then low oxygen; while
seated, hull and shields take damage (0-1, as 5.0.205 sends them) and the
"hit" annunciator blinks like the game's. A death ends the flight session.

    python mock_game.py <recording.jsonl> [--port 2942] [--speed 4] [--player NAME] [--loop] [--combat]

Then start the overlay with FY_OVERLAY_TELEMETRY=127.0.0.1:2942 (see README.md).
The descriptors (*.proto.desc) come from StarCitizen.exe, PTU 5.0.203 (13340069).
"""
import argparse
import json
import os
import time
from concurrent import futures

import grpc
from google.protobuf import descriptor_pb2, descriptor_pool, json_format, message_factory

HERE = os.path.dirname(os.path.abspath(__file__))
PKG = "sc.game.telemetry.v1"
SVC = f"{PKG}.GameTelemetryService"

pool = descriptor_pool.DescriptorPool()
for name in ("types.proto.desc", "api.proto.desc"):
    fd = descriptor_pb2.FileDescriptorProto()
    with open(os.path.join(HERE, name), "rb") as f:
        fd.ParseFromString(f.read())
    pool.Add(fd)


def M(name):
    return message_factory.GetMessageClass(pool.FindMessageTypeByName(f"{PKG}.{name}"))


def place(*names):
    return [{"id": n.lower().replace(" ", "_"), "display_name": n} for n in names]


START = {"hierarchy": place("Stanton", "ArcCorp", "Area18"), "jurisdiction": place("ArcCorp")[0], "armistice_zone": True}
QT_DEST = place("Baijini Point")[0]
END = {"hierarchy": place("Stanton", "ArcCorp", "Baijini Point"), "jurisdiction": place("ArcCorp")[0], "armistice_zone": True}
CONTRACT = {
    "revision": 1,
    "details": {
        "contract_id": "mock-contract-1",
        "title": "Deliver medical supplies",
        "giver_name": "Covalex",
        "current_objective": {"text": "Pick up the cargo at Area18"},
        "objectives_completed": 0,
        "objectives_total": 2,
    },
}


def load(path):
    with open(path, encoding="utf-8") as f:
        rows = [json.loads(line) for line in f if line.strip()]
    return [r["frame"] for r in rows if r.get("frame")]


def seated_range(frames):
    idx = [i for i, fr in enumerate(frames) if "vehicle" in fr]
    return (idx[0], idx[-1]) if idx else (None, None)


def upgrade(frames, player):
    """Adds the 5.0-only fields to 4.10 frames; returns dicts in the 5.0 schema."""
    first, last = seated_range(frames)
    out = []
    for i, fr in enumerate(frames):
        fr = json.loads(json.dumps(fr))
        seated = "vehicle" in fr
        actor = fr.setdefault("actor", {}).setdefault("state", {})
        actor["player_name"] = player
        # The flight goes from START to END; the jump lands two thirds of the way in.
        landed_after_jump = first is not None and i >= first + (last - first) * 2 // 3
        actor["location"] = END if landed_after_jump else START
        actor["tracked_contract"] = CONTRACT
        if seated:
            actor["operator_mode"] = "ACTOR_OPERATOR_MODE_FLIGHT"
            span = last - first
            a, b = first + span // 3, first + span * 2 // 3
            if a <= i < b:
                k = (i - a) / max(1, b - a)
                state = ("QUANTUM_TRAVEL_STATE_ALIGNING" if k < 0.15 else "QUANTUM_TRAVEL_STATE_TRAVELING")
                qt = {"state": state, "spool_ratio": min(1.0, k * 6), "calibration_ratio": min(1.0, k * 6),
                      "destination": QT_DEST, "eta_seconds": round((1 - k) * 60, 1), "remaining_distance_m": (1 - k) * 4.2e7}
            elif i >= b:
                qt = {"state": "QUANTUM_TRAVEL_STATE_COOLDOWN" if i < b + 50 else "QUANTUM_TRAVEL_STATE_IDLE"}
            else:
                qt = {"state": "QUANTUM_TRAVEL_STATE_IDLE"}
            fr["vehicle"].setdefault("state", {})["quantum_travel"] = qt
            name = fr["vehicle"]["state"].get("name", "")
            fr["vehicle"]["state"]["name"] = name.rsplit("_", 1)[0] if name.rsplit("_", 1)[-1].isdigit() else name
        else:
            actor["operator_mode"] = "ACTOR_OPERATOR_MODE_INACTIVE"
        fr["game"] = {"state": "GAME_STATE_IN_GAME", "menu_open": False, "game_mode": "SC_Default"}
        out.append(fr)
    return out


COMBAT_CYCLE = 100.0  # seconds
# (time, event) within the cycle.
COMBAT_EVENTS = [(35.0, "GAME_EVENT_TYPE_ACTOR_DOWNED"), (66.0, "GAME_EVENT_TYPE_ACTOR_DEAD"),
                 (76.0, "GAME_EVENT_TYPE_ACTOR_RESPAWN")]


def lerp(t, t0, t1, a, b):
    k = min(1.0, max(0.0, (t - t0) / (t1 - t0)))
    return a + (b - a) * k


def combat(fr, t, prev_t):
    """Overlays the injury cycle on one frame; t and prev_t are seconds into the cycle."""
    fr = json.loads(json.dumps(fr))
    if t < 20:
        hp, stress = 100.0, 0
    elif t < 35:
        hp, stress = lerp(t, 20, 35, 100, 35), lerp(t, 20, 35, 0, 70)
    elif t < 50:
        hp, stress = lerp(t, 35, 50, 12, 8), 80
    elif t < 60:
        hp, stress = lerp(t, 50, 60, 45, 60), lerp(t, 50, 60, 50, 25)
    elif t < 66:
        hp, stress = lerp(t, 60, 66, 60, 0), 90
    elif t < 76:
        hp, stress = 0.0, 0
    else:
        hp, stress = 100.0, lerp(t, 76, 100, 20, 0)
    actor = fr.setdefault("actor", {})
    vit = actor.setdefault("vitals", {})
    vit["health"] = {"current": round(hp, 1), "max": 100.0}
    vit["heart_rate"] = 0.0 if 66 <= t < 76 else vit.get("heart_rate", 65.0) + stress
    env = actor.setdefault("environment", {})
    if 82 <= t < 97:
        env["breathable_atmosphere"] = False
        vit["oxygen"] = {"current": round(lerp(t, 82, 97, 1.0, 0.25), 3), "max": 1.0}
    events = [{"type": e} for at, e in COMBAT_EVENTS if prev_t < at <= t]
    if events:
        fr.setdefault("events", {}).setdefault("events", []).extend(events)
    if "vehicle" in fr:
        st = fr["vehicle"].setdefault("state", {})
        st["health"] = round(lerp(t, 20, 35, 1.0, 0.55) if t < 76 else 1.0, 3)
        shield = lerp(t, 20, 30, 1.0, 0.15) if t < 40 else lerp(t, 40, 76, 0.15, 1.0)
        st["shields"] = {"level": round(shield, 3), "faces": [round(shield, 3)] * 4}
        # The real light blinks between nominal and major flashing while hits land.
        hit = 20 <= t < 35 and int(t * 2) % 2 == 0
        st.setdefault("annunciators", {})["hit"] = "ANNUNCIATOR_STATE_MAJOR_FLASHING" if hit else "ANNUNCIATOR_STATE_NOMINAL"
    return fr


def deployed(on):
    return "VEHICLE_COMPONENT_DEPLOYMENT_STATE_" + ("DEPLOYED" if on else "RETRACTED")


def assist(on):
    return {"enabled": True, "active": on}


# What each action changes in the vehicle's state, at once. The game tells no state of the ports or ATC.
ACTIONS = {
    "v_deploy_landing_system": ("flight.state.gear", deployed(True)),
    "v_retract_landing_system": ("flight.state.gear", deployed(False)),
    "v_open_all_doors": ("doors.open_state", "DOOR_OPEN_STATE_OPENED"),
    "v_close_all_doors": ("doors.open_state", "DOOR_OPEN_STATE_CLOSED"),
    "v_unlock_all_doors": ("doors.lock_state", "DOOR_LOCK_STATE_UNLOCKED"),
    "v_lights_on": ("lights_enabled", True),
    "v_lights_off": ("lights_enabled", False),
    "v_vtol_on": ("flight.state.vtol", deployed(True)),
    "v_vtol_off": ("flight.state.vtol", deployed(False)),
    "v_ifcs_vector_decoupling_on": ("flight.settings.ifcs_coupled", assist(False)),
    "v_ifcs_vector_decoupling_off": ("flight.settings.ifcs_coupled", assist(True)),
    "v_ifcs_gsafe_on": ("flight.settings.ifcs_g_safe", assist(True)),
    "v_ifcs_gsafe_off": ("flight.settings.ifcs_g_safe", assist(False)),
    "v_ifcs_speed_limiter_on": ("flight.settings.ifcs_speed_limiter", assist(True)),
    "v_ifcs_speed_limiter_off": ("flight.settings.ifcs_speed_limiter", assist(False)),
    "v_lock_all_doors": ("doors.lock_state", "DOOR_LOCK_STATE_LOCKED"),
    "v_unlock_all_ports": None,
    "v_lock_all_ports": None,
    "v_atc_request": None,
    "v_atc_loading_area_request": None,
    "v_light_amplification_on": ("flight.settings.flight_light_amplification", True),
    "v_light_amplification_off": ("flight.settings.flight_light_amplification", False),
    "v_transform_deploy": ("flight.state.transformation", deployed(True)),
    "v_transform_retract": ("flight.state.transformation", deployed(False)),
    "v_master_mode_set_nav": ("master_mode.mode", "VEHICLE_MASTER_MODE_NAVIGATION"),
    "v_master_mode_set_scm": ("master_mode.mode", "VEHICLE_MASTER_MODE_SCM"),
    "v_ifcs_gravity_compensation_on": ("flight.settings.ifcs_gravity_compensation", assist(True)),
    "v_ifcs_gravity_compensation_off": ("flight.settings.ifcs_gravity_compensation", assist(False)),
    "v_ifcs_wind_compensation_on": ("flight.settings.ifcs_wind_compensation", assist(True)),
    "v_ifcs_wind_compensation_off": ("flight.settings.ifcs_wind_compensation", assist(False)),
    "v_ifcs_proximity_assist_on": ("flight.settings.ifcs_proximity_assist", assist(True)),
    "v_ifcs_proximity_assist_off": ("flight.settings.ifcs_proximity_assist", assist(False)),
    "v_ifcs_stability_on": ("flight.settings.ifcs_stability", assist(True)),
    "v_ifcs_stability_off": ("flight.settings.ifcs_stability", assist(False)),
    # On foot. The game tells no state of these either.
    **dict.fromkeys([
        "toggle_flashlight",
        "toggleEquipHelmet",
        "visor_wipe",
        "mobiglas",
        "v_starmap",
        "pc_pit_inventory",
        "emote_wave",
        "emote_salute",
        "emote_agree",
        "emote_disagree",
        "emote_point",
        "emote_come",
        "emote_greet",
        "emote_wait",
        "emote_clap",
        "emote_cheer",
        "emote_dance",
        "emote_laugh",
        "emote_sit",
        "emote_sleep",
        "emote_bow",
        "emote_attention",
        "emote_atease",
        "emote_launch",
        "emote_whistle",
        "emote_flex",
        "emote_flirt",
        "emote_gasp",
        "emote_gloat",
        "emote_taunt",
        "emote_threaten",
        "emote_angry",
        "emote_rude",
        "emote_chicken",
        "emote_blah",
        "emote_bored",
        "emote_burp",
        "emote_cry",
        "emote_failure",
        "emote_smell",
    ]),
}


def switch(fr, switched):
    """The frame with what the overlay switched."""
    if not switched or "vehicle" not in fr:
        return fr
    fr = json.loads(json.dumps(fr))
    for path, value in list(switched.items()):
        *parents, key = path.split(".")
        at = fr["vehicle"].setdefault("state", {})
        for p in parents:
            at = at.setdefault(p, {})
        at[key] = value
    return fr


class Service:
    def __init__(self, frames, speed, loop, combat=False, actions=True):
        self.frames, self.speed, self.loop, self.combat, self.actions = frames, speed, loop, combat, actions
        self.switched = {}
        self.Resp = M("TelemetryStreamResponse")

    def stream(self, request, context):
        print("client connected", flush=True)
        seq = 0
        interval = 1 / 16 / self.speed  # the game streams at about 16 frames per second
        while context.is_active():
            for fr in self.frames:
                if not context.is_active():
                    break
                seq += 1
                if self.combat:
                    t = seq / 16 % COMBAT_CYCLE
                    fr = combat(fr, t, (seq - 1) / 16 % COMBAT_CYCLE if seq > 1 else -1)
                fr = switch(fr, self.switched)
                fr = dict(fr, header={"sequence": seq, "game_time_unix_ms": int(time.time() * 1000)})
                yield json_format.ParseDict(fr, self.Resp(), ignore_unknown_fields=True)
                time.sleep(interval)
            if not self.loop:
                # The game going back to the menu ends the session in the overlay.
                yield json_format.ParseDict({"game": {"state": "GAME_STATE_FRONT_END"}}, self.Resp())
                print("recording finished", flush=True)
                while context.is_active():
                    time.sleep(1)
        print("client disconnected", flush=True)

    def list_actions(self, request, context):
        return json_format.ParseDict({"actions": [{"action_name": n, "category": "mock"} for n in ACTIONS]},
                                     M("ListTriggerableActionsResponse")())

    def trigger(self, request, context):
        name = request.action_name
        if not self.actions:
            context.abort(grpc.StatusCode.PERMISSION_DENIED, "trigger_actions_enabled=0")
        if ACTIONS.get(name):
            path, value = ACTIONS[name]
            self.switched[path] = value
        print(f"action {name}", flush=True)
        status = "OK" if name in ACTIONS else "UNKNOWN_ACTION"
        return json_format.ParseDict({"status": f"TRIGGER_GAME_ACTION_STATUS_{status}"}, M("TriggerGameActionResponse")())


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("recording")
    ap.add_argument("--port", type=int, default=2942)
    ap.add_argument("--speed", type=float, default=1.0, help="replay speed factor")
    ap.add_argument("--player", default="MockPilot", help="in-game name; use your RSI handle to test the handle check")
    ap.add_argument("--loop", action="store_true")
    ap.add_argument("--combat", action="store_true", help="play an injury cycle for the vitals HUD")
    ap.add_argument("--no-actions", action="store_true", help="as with Game Telemetry Actions off in the game")
    args = ap.parse_args()

    frames = upgrade(load(args.recording), args.player)
    svc = Service(frames, args.speed, args.loop, args.combat, not args.no_actions)
    ser = lambda m: m.SerializeToString()
    handlers = grpc.method_handlers_generic_handler(SVC, {
        "TelemetryStream": grpc.unary_stream_rpc_method_handler(
            svc.stream, request_deserializer=M("TelemetryStreamRequest").FromString, response_serializer=ser),
        "ListTriggerableActions": grpc.unary_unary_rpc_method_handler(
            svc.list_actions, request_deserializer=M("ListTriggerableActionsRequest").FromString, response_serializer=ser),
        "TriggerGameAction": grpc.unary_unary_rpc_method_handler(
            svc.trigger, request_deserializer=M("TriggerGameActionRequest").FromString, response_serializer=ser),
    })
    server = grpc.server(futures.ThreadPoolExecutor(max_workers=8))
    server.add_generic_rpc_handlers((handlers,))
    server.add_insecure_port(f"127.0.0.1:{args.port}")
    server.start()
    seated = sum("vehicle" in f for f in frames)
    print(f"mock 5.0 telemetry on 127.0.0.1:{args.port}: {len(frames)} frames ({seated} seated), speed x{args.speed}"
          f"{', combat cycle' if args.combat else ''}", flush=True)
    server.wait_for_termination()


if __name__ == "__main__":
    main()
