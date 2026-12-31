"""Stands in for Fleetyards' login, squad API, beacons and live channels.

Follows fleetyards/fleetyards#6816 and #6819: /oauth, /v1/users/me, /v1/squads
and SquadStatusChannel on /cable, so squads can be tested without a local
Fleetyards. See README.md.

    python mock_fleetyards.py [--port 8270] [--bots 3] [--token-ttl 7200]

Any refresh token "user:<name>" logs in as that player. --bots adds players who
join every squad and send a status once a second. --event-in adds a fleet event the
player is confirmed for. POST /test/<action> (join, leave, revoke, drop, down, up, beacon, marker, help) plays what happens outside the overlay.
"""

import argparse
import asyncio
import json
import math
import random
import re
import time
import uuid
from datetime import datetime, timedelta, timezone
from urllib.parse import urlencode

from aiohttp import WSMsgType, web

ALPHABET = "23456789ABCDEFGHJKMNPQRSTUVWXYZ"
STATUS_TTL = 15
FIELDS = ("condition", "since", "health", "oxygen", "heartRate", "breathable", "ship", "location", "quantumTravel", "shard")

users = {}  # id -> {id, username}
tokens = {}  # access token -> {user, scopes, expires}
codes = {}  # authorization code -> scopes
squads = {}  # code -> {created_by, created_at, members: [id], statuses: {id: (status, at, monotonic)}}
sockets = []
enemies = {}  # user id -> {name in lower case: {name, note, addedAt}}
markers = {}  # id -> {the body, "id", "owner", "code": the squad it is shared with, "friends", "fleets": [their ids]}
beacons = []  # as the API lists them, plus "closed" and "declined": [id]
fleet = {"id": str(uuid.uuid5(uuid.NAMESPACE_DNS, "mock-fleet")), "name": "Mock Fleet", "slug": "mock"}
event = None  # {id, title, fleet, opensAt, startsAt, endsAt}
event_left = set()  # user ids


def iso(at):
    return at.isoformat(timespec="milliseconds").replace("+00:00", "Z")


def now():
    return iso(datetime.now(timezone.utc))


def user_for(name):
    uid = str(uuid.uuid5(uuid.NAMESPACE_DNS, name))
    return users.setdefault(uid, {"id": uid, "username": name})


def log(*what):
    print(time.strftime("%H:%M:%S"), *what, flush=True)


# --- Login -----------------------------------------------------------------

async def authorize(req):
    code = uuid.uuid4().hex
    codes[code] = req.query.get("scope", "")
    raise web.HTTPFound(req.query["redirect_uri"] + "?" + urlencode({"code": code, "state": req.query["state"]}))


async def token(req):
    form = await req.post()
    if form["grant_type"] == "authorization_code":
        scopes, name = codes.pop(form["code"], ""), args.player
    else:
        # "user:<name>" or, with an explicit list of scopes, "user:<name>:<scopes>"
        parts = form["refresh_token"].split(":", 2)
        if parts[0] != "user":
            return web.json_response({"error": "invalid_grant", "error_description": "mock: unknown refresh token"}, status=400)
        name, scopes = parts[1], parts[2] if len(parts) > 2 else args.scopes
    access = uuid.uuid4().hex
    tokens[access] = {"user": user_for(name), "scopes": scopes.split(), "expires": time.monotonic() + args.token_ttl}
    log("token for", name, "·", scopes)
    return web.json_response({
        "access_token": access, "token_type": "Bearer", "expires_in": args.token_ttl,
        "refresh_token": f"user:{name}:{scopes}", "scope": scopes,
    })


def bearer(req):
    kind, _, value = req.headers.get("Authorization", "").partition(" ")
    t = tokens.get(value) if kind == "Bearer" else None
    return t if t and t["expires"] > time.monotonic() else None


def auth(req, scope=None):
    t = bearer(req)
    if not t:
        raise web.HTTPUnauthorized()
    if scope and scope not in t["scopes"]:
        raise web.HTTPForbidden()
    return t["user"]


async def me(req):
    u = auth(req)
    return web.json_response({**u, "rsiHandle": u["username"], "supporter": args.supporter, "maintainer": False})


async def revoke(_req):
    return web.json_response({})


# --- Squads ----------------------------------------------------------------

def current(uid):
    return next((c for c, s in squads.items() if uid in s["members"]), None)


def squad_json(code):
    s = squads[code]
    members = []
    for uid in sorted(s["members"], key=lambda i: users[i]["username"]):
        status, at, t = s["statuses"].get(uid, (None, None, 0))
        fresh = time.monotonic() - t < STATUS_TTL
        members.append({"user": users[uid], "status": status if fresh else None, "at": at if fresh else None})
    squad = {"code": code, "createdById": s["created_by"], "createdAt": s["created_at"], "expiresAt": None, "members": members}
    if s.get("event"):
        squad["event"] = {k: event[k] for k in ("id", "title", "endsAt")}
    return squad


async def broadcast(code, message):
    for s in list(sockets):
        if s["code"] == code:
            await s["ws"].send_json({"identifier": s["identifier"], "message": message})
            # Like the real channel: somebody's own "left" ends their stream.
            if message["type"] == "left" and message["user"]["id"] == s["token"]["user"]["id"]:
                s["code"] = None


async def add(code, uid):
    if uid not in squads[code]["members"]:
        squads[code]["members"].append(uid)
        await broadcast(code, {"type": "joined", "user": users[uid]})


async def remove(code, uid):
    s = squads.get(code)
    if s and uid in s["members"]:
        s["members"].remove(uid)
        s["statuses"].pop(uid, None)
        if s.get("event"):
            event_left.add(uid)
        await broadcast(code, {"type": "left", "user": users[uid]})
        if not [m for m in s["members"] if m not in bots]:
            del squads[code]
        log(users[uid]["username"], "left", code)


async def create(req):
    u = auth(req, "game:live")
    old = current(u["id"])
    code = "".join(random.choices(ALPHABET, k=6))
    squads[code] = {"created_by": u["id"], "created_at": now(), "members": [], "statuses": {}}
    if old:
        await remove(old, u["id"])
    await add(code, u["id"])
    for b in bots:
        await add(code, b)
    log(u["username"], "created", code)
    return web.json_response(squad_json(code), status=201)


async def get_current(req):
    code = current(auth(req, "game:live")["id"])
    return web.json_response(squad_json(code)) if code else web.Response(status=204)


async def show(req):
    u, code = auth(req, "game:live"), req.match_info["code"].upper()
    if code not in squads or u["id"] not in squads[code]["members"]:
        raise web.HTTPNotFound()
    return web.json_response(squad_json(code))


async def join(req):
    u, code = auth(req, "game:live"), req.match_info["code"].upper()
    if code not in squads:
        raise web.HTTPNotFound()
    old = current(u["id"])
    if old and old != code:
        await remove(old, u["id"])
    await add(code, u["id"])
    log(u["username"], "joined", code)
    return web.json_response(squad_json(code), status=201)


async def leave(req):
    await remove(req.match_info["code"].upper(), auth(req, "game:live")["id"])
    return web.Response(status=204)


async def events(req):
    u = auth(req, "game:live")
    listed = event and event["endsAt"] > now()
    return web.json_response([{**event, "left": u["id"] in event_left}] if listed else [])


async def join_event(req):
    u = auth(req, "game:live")
    if not event or req.match_info["id"] != event["id"] or not event["opensAt"] <= now() < event["endsAt"]:
        raise web.HTTPNotFound()
    code = next((c for c, s in squads.items() if s.get("event")), None)
    if not code:
        code = "".join(random.choices(ALPHABET, k=6))
        squads[code] = {"created_by": u["id"], "created_at": now(), "members": [], "statuses": {}, "event": True}
        for b in bots:
            await add(code, b)
    old = current(u["id"])
    if old and old != code:
        await remove(old, u["id"])
    event_left.discard(u["id"])
    await add(code, u["id"])
    log(u["username"], "joined the event's squad", code)
    return web.json_response(squad_json(code))


# --- Kill-on-sight list ----------------------------------------------------

async def list_enemies(req):
    mine = enemies.get(auth(req, "game:enemies")["id"], {})
    return web.json_response(sorted(mine.values(), key=lambda e: e["addedAt"], reverse=True))


async def put_enemy(req):
    u, name, body = auth(req, "game:enemies"), req.match_info["name"], await req.json()
    if not re.fullmatch(r"[A-Za-z0-9_-]{1,60}", name) or len(body.get("note", "")) > 200:
        return web.json_response({"code": "enemies.update", "message": "mock: invalid"}, status=400)
    entry = enemies.setdefault(u["id"], {}).setdefault(name.lower(), {"name": name, "note": "", "addedAt": body.get("addedAt", now())})
    entry["note"] = body.get("note", entry["note"])
    log(u["username"], "listed", entry)
    return web.json_response(entry)


async def delete_enemy(req):
    u, name = auth(req, "game:enemies"), req.match_info["name"]
    enemies.get(u["id"], {}).pop(name.lower(), None)
    log(u["username"], "took off the list:", name)
    return web.json_response({"success": True})


# --- Beacons ---------------------------------------------------------------
# Everybody is in the mock fleet, and everybody's friend.

# --- Fleet contracts ---

def contract(i, title, kind, state="open", reward=None, rate=None, done=0, of=0, hours=None):
    return {
        "id": str(uuid.uuid5(uuid.NAMESPACE_DNS, f"contract-{i}")), "title": title, "slug": f"job-{i}", "kind": kind, "state": state,
        "rewardType": "fixed" if reward else "per_unit" if rate else "none", "reward": f"{reward or 0}.0", "rewardRate": rate and f"{rate}.0", "maxReward": f"{reward or (rate or 0) * of}.0",
        "deadline": hours and iso(datetime.now(timezone.utc) + timedelta(hours=hours)), "crewCount": 1 if state == "in_progress" else 0, "crewLimit": None,
        "progress": {"fraction": done / of if of else 0, "delivered": f"{done}.0", "requested": f"{of}.0", "unit": "scu" if of else None, "complete": False},
    }


async def my_fleets(req):
    auth(req, "fleet:read")
    # The second has no contracts, or not for this player.
    return web.json_response([fleet, {"id": str(uuid.uuid4()), "name": "Closed Fleet", "slug": "closed"}])


async def fleet_contracts(req):
    auth(req, "fleet:read")
    if req.match_info["slug"] != fleet["slug"]:
        return web.json_response({"code": "forbidden", "message": "This feature is not available"}, status=403)
    mine = [contract(1, "Haul medical supplies to Levski", "transport", "in_progress", reward=180000, done=96, of=320, hours=30)]
    open_ = [contract(2, "Buy 800 SCU Titanium", "procurement", rate=950, of=800, hours=100), contract(3, "Clear the bunkers on Daymar", "mission", reward=60000)]
    return web.json_response({"items": mine if req.query.get("mine") == "true" else open_, "meta": {}})


async def game_mission(req):
    if req.match_info["slug"] != "mock-board-break-supply-chain":
        raise web.HTTPNotFound()
    return web.json_response({
        "scRef": "4048a43b-0c2a-48eb-8210-1994ac4e98c8", "slug": req.match_info["slug"], "name": "Break Supply Chain", "org": {"name": "Northrock Service Group"},
        "rewards": [{"kind": "reputation", "amount": 175, "orgName": "Northrock Service Group", "outcome": "completed"}, {"kind": "currency", "calculated": True}],
        "blueprints": [{"name": "Badami Helmet"}, {"name": "Deadrig Shotgun"}, {"name": "Killshot Rifle"}],
    })


BEACON_KINDS = ("medical", "combat", "refuel", "transport", "cargo", "mining", "other")
BEACON_FIELDS = {"kind", "note", "reward", "helpersWanted", "squad", "friends", "fleetIds", "place", "position", "shard"}


def beacon_json(b, uid):
    mine, helping = b["user"]["id"] == uid, any(h["id"] == uid for h in b["helpers"])
    return {**{k: v for k, v in b.items() if k not in ("closed", "declined")}, "helperCount": len(b["helpers"]), "helping": helping, "declined": uid in b["declined"],
            "position": b["position"] if mine or helping else None}


def open_beacons(uid, own):
    squad = squads.get(current(uid), {"members": []})
    return [b for b in reversed(beacons) if not b["closed"] and b["expiresAt"] > now() and (b["user"]["id"] == uid) == own
            and (own or b["fleets"] or b["friends"] or b["squad"] and b["user"]["id"] in squad["members"])]


def the_beacon(req, uid, own):
    b = next((b for b in open_beacons(uid, own) if b["id"] == req.match_info["id"]), None)
    if not b:
        raise web.HTTPNotFound(text=json.dumps({"code": "not_found", "message": "mock: no such beacon"}), content_type="application/json")
    return b


def squad_of(uid):
    return next((code for code, q in squads.items() if uid in q["members"]), None)


def marker_json(m, uid):
    mine = m["owner"] == uid
    out = {k: v for k, v in m.items() if k not in ("owner", "code")}
    out |= {"fleets": [fleet] if m["fleets"] else [], "squad": m["code"] is not None and m["code"] == squad_of(uid), "location": None, "path": []}
    return out if mine else out | {"ship": None, "received": False, "user": users[m["owner"]]}


async def markers_changed():
    for s in list(sockets):
        if s["markers"]:
            await s["ws"].send_json({"identifier": s["markers"], "message": {"type": "changed"}})


async def list_markers(req):
    uid = auth(req, "game:markers")["id"]
    code = squad_of(uid)
    in_squad = lambda m: code and m["code"] == code and m["owner"] in squads[code]["members"]
    theirs = [m for m in markers.values() if m["owner"] != uid and (in_squad(m) or m["friends"] or m["fleets"])]
    return web.json_response({
        "markers": [marker_json(m, uid) for m in reversed(markers.values()) if m["owner"] == uid],
        "shared": [marker_json(m, uid) for m in theirs],
        "fleets": [fleet],
        "friendCount": len(users) - 1,
    })


async def put_marker(req):
    uid, mid, body = auth(req, "game:markers")["id"], req.match_info["id"], await req.json()
    old = markers.get(mid)
    if old and old["owner"] != uid or not body.get("name") or not body.get("position"):
        return web.json_response({"code": "markers.update", "message": "mock: invalid"}, status=400)
    markers[mid] = {"id": mid, "note": "", "near": None, "ship": None, "received": False} | body | {"owner": uid, **{k: old[k] if old else none for k, none in (("code", None), ("friends", False), ("fleets", []))}}
    log(users[uid]["username"], "changed marker" if old else "added marker", body["name"])
    await markers_changed()
    return web.json_response(marker_json(markers[mid], uid))


async def delete_marker(req):
    uid, mid = auth(req, "game:markers")["id"], req.match_info["id"]
    if mid in markers and markers[mid]["owner"] == uid:
        log(users[uid]["username"], "removed marker", markers.pop(mid)["name"])
        await markers_changed()
    return web.json_response({"success": True})


async def share_marker(req):
    uid, mid, to = auth(req, "game:markers")["id"], req.match_info["id"], await req.json()
    m = markers.get(mid)
    if not m or m["owner"] != uid:
        return web.json_response({"code": "not_found", "message": "mock: no such marker"}, status=404)
    if to["squad"] and not squad_of(uid):
        return web.json_response({"code": "marker_no_squad", "message": "Join a squad first."}, status=409)
    m |= {"code": squad_of(uid) if to["squad"] else None, "friends": to["friends"], "fleets": [i for i in to["fleetIds"] if i == fleet["id"]]}
    log(users[uid]["username"], "shares marker", m["name"], to)
    await markers_changed()
    return web.json_response(marker_json(m, uid))


async def beacons_changed(beacon_id):
    for s in list(sockets):
        if s["beacons"]:
            await s["ws"].send_json({"identifier": s["beacons"], "message": {"type": "changed", "id": beacon_id}})


async def call_for_help(user, body):
    at = datetime.now(timezone.utc)
    b = {
        "id": str(uuid.uuid4()), "kind": body["kind"], "note": (body.get("note") or "").strip(), "reward": body.get("reward"), "user": user,
        "squad": bool(body.get("squad")), "friends": bool(body.get("friends")), "fleets": [fleet] if fleet["id"] in (body.get("fleetIds") or []) else [],
        "place": body.get("place"), "position": body.get("position"), "shard": body.get("shard"),
        "helpersWanted": body.get("helpersWanted", 1), "helpers": [], "declined": [], "closed": False,
        "createdAt": iso(at), "expiresAt": iso(at + timedelta(hours=1)),
    }
    beacons.append(b)
    await beacons_changed(b["id"])
    return b


async def list_beacons(req):
    uid = auth(req, "game:beacons")["id"]
    own = open_beacons(uid, True)
    return web.json_response({
        "own": beacon_json(own[0], uid) if own else None, "beacons": [beacon_json(b, uid) for b in open_beacons(uid, False)], "fleets": [fleet],
        "friendCount": len(bots),
    })


async def send_beacon(req):
    u, body = auth(req, "game:beacons"), await req.json()
    reward = body.get("reward")
    problem = (f"unknown fields {sorted(set(body) - BEACON_FIELDS)}" if set(body) - BEACON_FIELDS
               else "unknown kind" if body.get("kind") not in BEACON_KINDS
               else "reward" if reward is not None and not 1 <= reward <= 1_000_000_000
               else "nobody to ask" if not (body.get("squad") and current(u["id"])) and not (body.get("friends") and bots) and fleet["id"] not in (body.get("fleetIds") or [])
               else "you already have an open beacon" if open_beacons(u["id"], True) else None)
    if problem:
        log("REFUSED beacon from", u["username"], "·", problem)
        error = {"attribute": "base", "messages": [{"code": "invalid", "message": f"mock: {problem}"}]}
        return web.json_response({"code": "validation_error.beacons.create", "message": "Could not send the beacon", "errors": [error]}, status=400)
    b = await call_for_help(u, body)
    log(u["username"], "sent a beacon:", {k: v for k, v in body.items() if v})
    return web.json_response(beacon_json(b, u["id"]), status=201)


async def close_beacon(req):
    b = the_beacon(req, auth(req, "game:beacons")["id"], True)
    b["closed"] = True
    await beacons_changed(b["id"])
    log("beacon closed:", (await req.json())["outcome"])
    return web.json_response({"success": True})


async def respond_to_beacon(req):
    u = auth(req, "game:beacons")
    b = the_beacon(req, u["id"], False)
    if u not in b["helpers"]:
        code = "declined" if u["id"] in b["declined"] else "full" if len(b["helpers"]) >= b["helpersWanted"] else None
        if code:
            return web.json_response({"code": f"beacon_{code}", "message": f"mock: {code}"}, status=409)
        b["helpers"].append(u)
        await beacons_changed(b["id"])
        log(u["username"], "is on the way to", b["user"]["username"])
    return web.json_response(beacon_json(b, u["id"]))


async def withdraw_from_beacon(req):
    u = auth(req, "game:beacons")
    for b in beacons:
        if b["id"] == req.match_info["id"] and u in b["helpers"]:
            b["helpers"].remove(u)
            await beacons_changed(b["id"])
    return web.json_response({"success": True})


async def decline_helper(req):
    b = the_beacon(req, auth(req, "game:beacons")["id"], True)
    helper = next((h for h in b["helpers"] if h["id"] == req.match_info["user"]), None)
    if helper:
        b["helpers"].remove(helper)
        b["declined"].append(helper["id"])
        await beacons_changed(b["id"])
    return web.json_response({"success": True})


sent = {}  # (user id, second) -> messages


def complaint(uid, data):
    """Why the real channel would drop or cut this message, if it would."""
    key = (uid, int(time.time()))
    sent[key] = sent.get(key, 0) + 1
    status = data.get("status") or {}
    ship, jump = status.get("ship"), status.get("quantumTravel")
    places = [status.get("location"), (jump or {}).get("destination")]
    unknown = set(status) - set(FIELDS) | set(ship or {}) - {"className", "hull", "shields", "underFire"} | set(jump or {}) - {"etaSeconds", "destination"}
    if sent[key] > 4:
        return "more than 4 a second"
    if len(json.dumps(data)) > 2048:
        return "over 2 KB"
    if unknown:
        return f"unknown fields {sorted(unknown)}"
    if status.get("condition") not in ("ok", "downed", "dead", "unknown"):
        return "bad condition"
    if ship and not re.fullmatch(r"[A-Za-z0-9_]{1,64}", ship["className"]):
        return "bad ship class name"
    if any(p and not re.fullmatch(r"[A-Za-z0-9_]{1,128}", p["id"]) for p in places):
        return "bad location id"
    path = (status.get("location") or {}).get("hierarchy") or []
    if len(path) > 8 or any(not re.fullmatch(r"[A-Za-z0-9_]{1,128}", p.get("id", "")) for p in path):
        return "bad location path"
    shard = status.get("shard")
    if shard is not None and not re.fullmatch(r"[A-Za-z0-9_]{1,128}", shard):
        return "bad shard"


async def publish(code, uid, status):
    status = {k: status.get(k) for k in FIELDS}
    at = now()
    squads[code]["statuses"][uid] = (status, at, time.monotonic())
    await broadcast(code, {"type": "status", "user": users[uid], "status": status, "at": at})


# --- The live channel ------------------------------------------------------

async def cable(req):
    # ActionCable refuses a connection without an allowed Origin with a 404.
    if req.headers.get("Origin") != f"http://{req.host}":
        log("cable refused: Origin", req.headers.get("Origin"))
        raise web.HTTPNotFound()
    ws = web.WebSocketResponse(protocols=("actioncable-v1-json",))
    await ws.prepare(req)
    t = bearer(req)
    if not t:
        log("cable refused: token")
        await ws.send_json({"type": "disconnect", "reason": "unauthorized", "reconnect": False})
        await ws.close()
        return ws
    s = {"ws": ws, "token": t, "code": None, "identifier": None, "beacons": None, "markers": None}
    sockets.append(s)
    await ws.send_json({"type": "welcome"})
    log("cable open for", t["user"]["username"])
    try:
        async for msg in ws:
            if msg.type != WSMsgType.TEXT:
                continue
            cmd = json.loads(msg.data)
            params = json.loads(cmd["identifier"])
            uid = t["user"]["id"]
            if cmd["command"] == "subscribe" and params["channel"] == "BeaconsChannel":
                ok = "game:beacons" in t["scopes"]
                if ok:
                    s["beacons"] = cmd["identifier"]
                await ws.send_json({"identifier": cmd["identifier"], "type": "confirm_subscription" if ok else "reject_subscription"})
                log(t["user"]["username"], "hears of beacons" if ok else "may not hear of beacons", "· presence", req.headers.get("X-Fleetyards-Presence", "on"))
            elif cmd["command"] == "subscribe" and params["channel"] == "MarkersChannel":
                ok = "game:markers" in t["scopes"]
                if ok:
                    s["markers"] = cmd["identifier"]
                await ws.send_json({"identifier": cmd["identifier"], "type": "confirm_subscription" if ok else "reject_subscription"})
            elif cmd["command"] == "subscribe":
                code = params.get("code")
                ok = (params["channel"] == "SquadStatusChannel" and "game:live" in t["scopes"]
                      and code in squads and uid in squads[code]["members"])
                if ok:
                    s["code"], s["identifier"] = code, cmd["identifier"]
                await ws.send_json({"identifier": cmd["identifier"], "type": "confirm_subscription" if ok else "reject_subscription"})
                log(t["user"]["username"], "subscribed to" if ok else "rejected for", code)
            elif cmd["command"] == "message" and s["code"]:
                data = json.loads(cmd["data"])
                if data.get("action") == "publish":
                    problem = complaint(uid, data)
                    if problem:
                        log("REFUSED status from", t["user"]["username"], "·", problem)
                    if not problem or "more than" not in problem and "over" not in problem:
                        await publish(s["code"], uid, data["status"])
    finally:
        sockets.remove(s)
        log("cable closed for", t["user"]["username"])
    return ws


async def ping(_app):
    while True:
        await asyncio.sleep(3)
        for s in list(sockets):
            if s["token"]["expires"] < time.monotonic():
                await s["ws"].send_json({"type": "disconnect", "reason": "unauthorized", "reconnect": True})
                await s["ws"].close()
            elif not s["ws"].closed:
                await s["ws"].send_json({"type": "ping", "message": int(time.time())})


# --- Players who aren't there ----------------------------------------------

bots = {}  # id -> forced condition or None


def bot_status(i, forced):
    t = time.time() + i * 40
    if forced != "downed":
        hp = 80 + 20 * math.sin(t / 9)
        return {
            "condition": "ok", "since": None, "health": {"current": round(hp, 1), "max": 100}, "oxygen": {"current": 1, "max": 1},
            "heartRate": round(75 + 10 * math.sin(t / 5)), "breathable": True,
            "ship": None if i % 3 == 2 else {
                "className": ("ANVL_Carrack", "DRAK_Cutlass_Black")[i % 2], "hull": 0.9,
                "shields": round(0.5 + 0.5 * math.sin(t / 7), 2), "underFire": math.sin(t / 7) < -0.3},
            "location": {"id": "Nyx1", "displayName": "Nyx I"},
            # Those in the first ship are jumping together half of the time.
            "quantumTravel": {"etaSeconds": round(60 - time.time() % 120, 1), "destination": {"id": "BaijiniPoint", "displayName": "Baijini Point"}}
            if i % 6 == 0 and time.time() % 120 < 60 else None,
        }
    return {
        "condition": "downed", "since": down_since, "health": {"current": 9, "max": 100}, "oxygen": {"current": 1, "max": 1},
        "heartRate": 140, "breathable": True, "ship": None, "location": None,
    }


down_since = None


async def play_bots(_app):
    while True:
        await asyncio.sleep(1)
        for code in list(squads):
            # The last bot never sends anything.
            for i, uid in enumerate(list(bots)[:-1] if len(bots) > 1 else list(bots)):
                if code in squads and uid in squads[code]["members"]:
                    await publish(code, uid, bot_status(i, bots[uid]))


async def test(req):
    """join: the player starts a squad on the website; leave: they leave there; revoke: every token ends;
    drop: connections break; down/up: the first bot goes down or recovers;
    beacon: the first bot calls the fleet; marker: it shares one with the squad, friends and fleet, or takes it back; help: the last bot answers the player's beacon."""
    global down_since
    action = req.match_info["action"]
    if action == "join":
        code, uid = "".join(random.choices(ALPHABET, k=6)), user_for(args.player)["id"]
        squads[code] = {"created_by": uid, "created_at": now(), "members": [], "statuses": {}}
        for m in [uid, *bots]:
            await add(code, m)
    elif action == "leave":
        for code in list(squads):
            for uid in [m for m in squads[code]["members"] if m not in bots]:
                await remove(code, uid)
    elif action == "revoke":
        tokens.clear()
        for s in list(sockets):
            await s["ws"].send_json({"type": "disconnect", "reason": "unauthorized", "reconnect": True})
            await s["ws"].close()
    elif action == "drop":
        for s in list(sockets):
            s["ws"]._req.transport.abort()
    elif action in ("down", "up"):
        down_since = now()
        bots[next(iter(bots))] = "downed" if action == "down" else None
    elif action == "beacon":
        for b in beacons:
            b["closed"] = b["closed"] or b["user"]["id"] in bots
        await call_for_help(users[next(iter(bots))], {
            "kind": "medical", "note": "Downed outside the bunker, bring a medgun", "reward": 25000, "fleetIds": [fleet["id"]],
            "place": {"id": "Nyx1", "displayName": "Nyx I", "hierarchy": [{"id": "NyxSolarSystem", "displayName": "Nyx System"}, {"id": "Nyx1", "displayName": "Nyx I"}]},
            # In open space, which needs no planet to match.
            "position": {"system": "nyx", "body": None, "pos": [1.2e10, -3.4e10, 5e8], "at": now(), "gameTime": None},
        })
    elif action == "marker":
        bot = next(iter(bots))
        mine = [m["id"] for m in markers.values() if m["owner"] == bot]
        for mid in mine:
            del markers[mid]
        if not mine:
            mid = str(uuid.uuid4())
            markers[mid] = {
                "id": mid, "name": "Ambush", "note": "Two of them behind the rock", "kind": "danger", "near": None, "ship": None, "received": False,
                "position": {"system": "nyx", "body": None, "pos": [1.2e10, -3.4e10, 5e8], "at": now(), "gameTime": None},
                "owner": bot, "code": squad_of(bot), "friends": True, "fleets": [fleet["id"]],
            }
        await markers_changed()
    elif action == "help":
        for b in open_beacons(user_for(args.player)["id"], True):
            b["helpers"].append(users[list(bots)[-1]])
            await beacons_changed(b["id"])
    else:
        raise web.HTTPNotFound()
    log("test:", action)
    return web.json_response({"squads": list(squads)})


async def background(app):
    tasks = [asyncio.create_task(f(app)) for f in (ping, play_bots)]
    yield
    for t in tasks:
        t.cancel()


if __name__ == "__main__":
    ap = argparse.ArgumentParser()
    ap.add_argument("--port", type=int, default=8270)
    ap.add_argument("--player", default="MockPilot", help="who a browser login logs in as")
    ap.add_argument("--scopes", default="public profile:read hangar:read game:write game:live game:enemies game:beacons game:markers fleet:read", help="scopes of a bare refresh token")
    ap.add_argument("--bots", type=int, default=3)
    ap.add_argument("--supporter", action="store_true", help="players support Fleetyards, and can use every look")
    ap.add_argument("--token-ttl", type=int, default=7200, help="seconds an access token lasts")
    ap.add_argument("--event-in", type=float, metavar="MINUTES", help="a fleet event that starts then; negative for one already running")
    args = ap.parse_args()
    if args.event_in is not None:
        starts = datetime.now(timezone.utc) + timedelta(minutes=args.event_in)
        event = {
            "id": str(uuid.uuid4()), "title": "Operation Mockingbird", "fleet": {"id": str(uuid.uuid4()), "name": "Mock Fleet", "slug": "mock"},
            "opensAt": iso(starts - timedelta(minutes=15)), "startsAt": iso(starts), "endsAt": iso(starts + timedelta(hours=4)),
        }
    names = ["mk_tracer", "Juno", "quiet_one", "Bex", "rho"] + [f"wing_{i}" for i in range(6, args.bots + 1)]
    for name in names[: args.bots]:
        bots[user_for(name)["id"]] = None
    app = web.Application()
    app.add_routes([
        web.get("/oauth/authorize", authorize), web.post("/oauth/token", token), web.post("/oauth/revoke", revoke),
        web.get("/v1/users/me", me), web.get("/v1/squads/current", get_current), web.post("/v1/squads", create),
        web.get("/v1/squads/events", events), web.post("/v1/squads/events/{id}/members", join_event),
        web.get("/v1/squads/{code}", show), web.post("/v1/squads/{code}/members", join),
        web.delete("/v1/squads/{code}/members/me", leave), web.get("/cable", cable),
        web.get("/v1/enemies", list_enemies), web.put("/v1/enemies/{name}", put_enemy), web.delete("/v1/enemies/{name}", delete_enemy), web.post("/test/{action}", test),
        web.get("/v1/markers", list_markers), web.put("/v1/markers/{id}", put_marker), web.delete("/v1/markers/{id}", delete_marker),
        web.put("/v1/markers/{id}/sharing", share_marker),
        web.get("/v1/missions/{slug}", game_mission), web.get("/v1/fleets/my", my_fleets), web.get("/v1/fleets/{slug}/contracts", fleet_contracts), web.get("/v1/beacons", list_beacons), web.post("/v1/beacons", send_beacon), web.put("/v1/beacons/{id}/close", close_beacon),
        web.post("/v1/beacons/{id}/response", respond_to_beacon), web.delete("/v1/beacons/{id}/response", withdraw_from_beacon),
        web.delete("/v1/beacons/{id}/helpers/{user}", decline_helper),
    ])
    app.cleanup_ctx.append(background)
    log(f"mock Fleetyards on http://localhost:{args.port}")
    web.run_app(app, host="127.0.0.1", port=args.port, print=None)
