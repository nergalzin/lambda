#!/usr/bin/env python3
"""Writes a library of made-up games, with covers drawn here: demo-library.py FOLDER

It is for the pictures of the README (see scripts/screenshots.sh). Needs Pillow.
"""

import json
import math
import random
import sys
import time
from pathlib import Path

from PIL import Image, ImageDraw, ImageFilter, ImageFont

W, H = 800, 1200
FONTS = [
    "/usr/share/fonts/Adwaita/AdwaitaSans-Regular.ttf",
    "/usr/share/fonts/TTF/DejaVuSans-Bold.ttf",
    "/usr/share/fonts/truetype/dejavu/DejaVuSans-Bold.ttf",
]
DAY = 86400


def planet(d, r):
    for _ in range(150):
        x, y, s = r.randrange(W), r.randrange(800), r.choice((2, 3, 5))
        d.ellipse((x, y, x + s, y + s), fill="#ffffff")
    d.ellipse((220, 230, 580, 590), fill="#ffb86b")
    d.ellipse((275, 245, 600, 570), fill="#a8407c")
    d.ellipse((80, 370, 720, 470), outline="#ffe3c2", width=9)


def crown(d, r):
    d.polygon([(190, 600), (170, 340), (300, 470), (400, 270), (500, 470), (630, 340), (610, 600)], fill="#e2b23f")
    d.rectangle((190, 600, 610, 660), fill="#a87a1c")
    for x, y in ((170, 330), (400, 255), (630, 330)):
        d.ellipse((x - 32, y - 32, x + 32, y + 32), fill="#d8344a")


def waves(d, r):
    d.ellipse((470, 150, 640, 320), fill="#fff1c4")
    for i, color in enumerate(("#1f7d86", "#2a8f94", "#3aa3a3", "#55b8b1", "#7accc0")):
        top = 420 + i * 95
        line = [(x, top + 38 * math.sin(x / (75 + 9 * i) + i * 1.7)) for x in range(0, W + 9, 8)]
        d.polygon(line + [(W, H), (0, H)], fill=color)


def sunset(d, r):
    d.ellipse((200, 230, 600, 630), fill="#ff8a5c")
    for i in range(7):
        d.rectangle((150, 440 + i * 30, 650, 440 + i * 30 + 6 + i * 2), fill="#3b1d72")
    d.rectangle((0, 650, W, H), fill="#5b2374")
    for x in range(-1200, 2100, 130):
        d.line((400 + (x - 400) * 0.18, 650, x, H), fill="#c758a4", width=4)
    for i in range(9):
        y = 650 + 8 * i * i
        d.line((0, y, W, y), fill="#c758a4", width=4)


def radar(d, r):
    for i in range(1, 9):
        d.ellipse((400 - 48 * i, 440 - 48 * i, 400 + 48 * i, 440 + 48 * i), outline="#a9cdf0", width=8)
    for a in range(0, 360, 30):
        x, y = math.cos(math.radians(a)), math.sin(math.radians(a))
        d.line((400 + 60 * x, 440 + 60 * y, 400 + 400 * x, 440 + 400 * y), fill="#5f8fc0", width=3)
    d.ellipse((365, 405, 435, 475), fill="#ffffff")


def frames(d, r):
    for i, color in enumerate(("#ff3fa4", "#38d6ff", "#ffcf4a", "#ff3fa4", "#38d6ff")):
        s = 300 - i * 55
        d.rounded_rectangle((400 - s, 440 - s, 400 + s, 440 + s), 20, outline=color, width=14)


def leaves(d, r):
    for _ in range(70):
        x, y, s = r.randrange(-50, W), r.randrange(-50, 850), r.randrange(60, 170)
        color = r.choice(("#2f8a4c", "#45a85f", "#6cc27a", "#1f6b3b"))
        d.chord((x, y, x + s, y + s * 0.7), r.randrange(360), r.randrange(361, 620), fill=color)
    d.ellipse((330, 330, 470, 470), fill="#fff3b8")


def circuit(d, r):
    for _ in range(34):
        x, y = r.randrange(0, W, 50), r.randrange(0, 850, 50)
        line = [(x, y)]
        for _ in range(3):
            x += r.choice((-100, 0, 100))
            y += r.choice((50, 100))
            line += [(x, line[-1][1]), (x, y)]
        d.line(line, fill="#e08a2e", width=7)
        d.ellipse((x - 14, y - 14, x + 14, y + 14), fill="#ffd27a")


def hexagons(d, r):
    for row in range(8):
        for column in range(7):
            x, y = 70 + column * 115 + (row % 2) * 57, 110 + row * 100
            points = [(x + 58 * math.sin(math.radians(a)), y + 58 * math.cos(math.radians(a))) for a in range(0, 360, 60)]
            d.polygon(points, fill=r.choice(("#17407a", "#2c69b0", "#4e93d8", "#0f2c59")), outline="#08172f")


def car(d, r):
    for i in range(-3, 9):
        d.polygon([(i * 150, 850), (i * 150 + 70, 850), (i * 150 + 520, 0), (i * 150 + 450, 0)], fill="#f05ba0")
    d.rounded_rectangle((180, 500, 620, 590), 40, fill="#2a0f33")
    d.polygon([(280, 505), (340, 420), (480, 420), (550, 505)], fill="#2a0f33")
    for x in (280, 520):
        d.ellipse((x - 50, 545, x + 50, 645), fill="#0f0514", outline="#f7c4dd", width=10)


def lighthouse(d, r):
    d.polygon([(400, 270), (W, 90), (W, 430)], fill="#ffe28a")
    d.polygon([(330, 800), (355, 330), (445, 330), (470, 800)], fill="#fbf4e6")
    for y in (420, 560, 700):
        d.rectangle((345, y, 455, y + 60), fill="#e4573d")
    d.rectangle((345, 230, 455, 330), fill="#33475b")
    d.polygon([(330, 235), (400, 160), (470, 235)], fill="#e4573d")
    d.polygon([(0, 850), (250, 760), (560, 780), (W, 860), (W, H), (0, H)], fill="#26384a")


def gears(d, r):
    for x, y, s, color in ((300, 360, 190, "#c9d9e4"), (560, 590, 140, "#8fb0c4"), (250, 680, 100, "#e8a24c")):
        for a in range(0, 360, 30):
            cx, cy = x + s * math.cos(math.radians(a)), y + s * math.sin(math.radians(a))
            d.ellipse((cx - s / 6, cy - s / 6, cx + s / 6, cy + s / 6), fill=color)
        d.ellipse((x - s, y - s, x + s, y + s), fill=color)
        d.ellipse((x - s / 2.4, y - s / 2.4, x + s / 2.4, y + s / 2.4), fill="#25465c")


def reactor(d, r):
    for i, color in enumerate(("#1d4d33", "#27794a", "#38ad62", "#7be58d", "#eaffe0")):
        s = 330 - i * 66
        points = [(400 + s * math.cos(math.radians(a + i * 15)), 430 + s * math.sin(math.radians(a + i * 15))) for a in range(0, 360, 60)]
        d.polygon(points, fill=color)


def lantern(d, r):
    for i, color in enumerate(("#123049", "#1b4560", "#2b6277", "#4d8a8c")):
        s = 390 - i * 75
        d.ellipse((400 - s, 430 - s, 400 + s, 430 + s), fill=color)
    d.arc((300, 180, 500, 380), 180, 360, fill="#f1d9a0", width=14)
    d.rounded_rectangle((290, 290, 510, 590), 50, fill="#ffc35a", outline="#5b3a17", width=18)
    d.ellipse((350, 370, 450, 510), fill="#fff6d6")


# id, source, name, developer, colors, drawing, rating, reports, hours, days since it was played
GAMES = [
    ("steam_9000001", "steam", "Nebula Drifter", "Moonlit Forge", "#1b1450 #9a2f6d", planet, "gold", 212, 46.5, 0),
    ("heroic_gog_regent", "heroic_gog", "Cinder Regent", "Red Quill Games", "#2a0a12 #7a1526", crown, "platinum", 640, 88.2, 1),
    ("lutris_wine_3", "lutris_wine", "Tide Cartographer", "Saltglass", "#07404f #1b7480", waves, "platinum", 95, 12.4, 2),
    ("faugus_harbor", "faugus", "Pixel Harbor", "Two Gulls Studio", "#34167a #d05a80", sunset, "gold", 58, 5.7, 4),
    ("steam_9000002", "steam", "Iron Meridian", "Northbound Works", "#132a4c #44709f", radar, "silver", 33, 131.0, 9),
    ("heroic_epic_saints", "heroic_epic", "Neon Parish", "Afterglow Dept.", "#0f0730 #371064", frames, "platinum", 410, 23.1, 12),
    ("steam_9000003", "steam", "Mossgrove Post", "Fern & Kettle", "#0f4a2e #5fb06b", leaves, "platinum", 301, 61.8, 20),
    ("desktop_ashen", "desktop", "Ashen Circuit", "Copperline", "#170b08 #5b230f", circuit, "gold", 77, 8.9, 26),
    ("steam_9000004", "steam", "Comet Gambit", "Sixfold", "#071a3a #1d4f94", hexagons, "bronze", 19, 17.3, 40),
    ("imported_1", "imported", "Velvet Rally", "Apex Teatime", "#5a0f55 #d42f7c", car, None, 0, 3.2, 55),
    ("steam_9000005", "steam", "Paper Lighthouse", "Moonlit Forge", "#5aa0c8 #f0c9a0", lighthouse, "platinum", 128, 0, None),
    ("lutris_wine_7", "lutris_wine", "Clockwork Tundra", "Northbound Works", "#3c6a84 #a9c9d6", gears, "gold", 44, 0, None),
    ("heroic_gog_reactor", "heroic_gog", "Quiet Reactor", "Halflight Lab", "#07150f #12402a", reactor, "platinum", 87, 0, None),
    ("steam_9000006", "steam", "Lantern Below", "Saltglass", "#050f1c #12364a", lantern, "gold", 150, 0, None),
]
FAVORITES = {"Nebula Drifter", "Cinder Regent", "Mossgrove Post"}
COLLECTIONS = {
    "Cozy Evenings": {"Tide Cartographer", "Pixel Harbor", "Mossgrove Post", "Paper Lighthouse", "Lantern Below"},
    "Finish This Year": {"Nebula Drifter", "Iron Meridian", "Ashen Circuit"},
    "With Friends": {"Velvet Rally", "Comet Gambit"},
}


def font(size):
    for path in FONTS:
        if Path(path).exists():
            face = ImageFont.truetype(path, size)
            try:
                face.set_variation_by_axes([size if axis["name"] == b"Optical Size" else 800 for axis in face.get_variation_axes()])
            except OSError:
                pass
            return face
    return ImageFont.load_default(size)


def cover(name, colors, draw):
    top, bottom = (Image.new("RGB", (W, H), color) for color in colors.split())
    image = Image.composite(bottom, top, Image.linear_gradient("L").resize((W, H)))
    draw(ImageDraw.Draw(image), random.Random(name))
    # Dark at the bottom, for the title and the badges of the app
    shade = Image.linear_gradient("L").resize((W, 620)).point(lambda value: int(value * 0.8))
    image.paste(Image.new("RGB", (W, 620), "#08060c"), (0, H - 620), shade)
    text = "\n".join(name.upper().split(" ", 1))
    size = 104
    while ImageDraw.Draw(image).multiline_textbbox((0, 0), text, font(size), spacing=14)[2] > W - 110:
        size -= 4
    place = dict(xy=(W / 2, 925), text=text, font=font(size), spacing=14, align="center", anchor="mm")
    glow = Image.new("L", (W, H))
    ImageDraw.Draw(glow).multiline_text(fill=190, **place)
    image.paste("#000000", (0, 0, W, H), glow.filter(ImageFilter.GaussianBlur(14)))
    ImageDraw.Draw(image).multiline_text(fill="#ffffff", **place)
    return image.resize((400, 600), Image.LANCZOS)


def wide(name, colors, draw):
    """What is behind the game: the drawing of its cover on one side, without the name."""
    top, bottom = (Image.new("RGB", (1920, 620), color) for color in colors.split())
    image = Image.composite(bottom, top, Image.linear_gradient("L").resize((1920, 620)))
    near, far = (Image.new("RGB", (W, H), color) for color in colors.split())
    side = Image.composite(far, near, Image.linear_gradient("L").resize((W, H)))
    draw(ImageDraw.Draw(side), random.Random(name))
    side = side.filter(ImageFilter.GaussianBlur(1.3)).crop((0, 60, W, 860)).resize((1000, 1000), Image.LANCZOS).crop((0, 150, 1000, 770))
    edge = Image.new("L", (1000, 620), 255)
    ramp = Image.linear_gradient("L").rotate(90).resize((220, 620))
    edge.paste(ramp, (0, 0))
    edge.paste(ramp.transpose(Image.Transpose.FLIP_LEFT_RIGHT), (780, 0))
    image.paste(side, (820, 0), edge)
    return image


def main():
    root = Path(sys.argv[1])
    now = int(time.time())
    steam = root / "home/.steam/steam"
    for folder in (root / "games", root / "covers", root / "art", root / "cache", steam / "steamapps", steam / "userdata/1/config"):
        folder.mkdir(parents=True, exist_ok=True)
    apps, names, sessions = {}, {}, []
    for position, (game_id, source, name, developer, colors, draw, tier, reports, hours, days) in enumerate(GAMES):
        game = {
            "game_id": game_id, "source": source, "name": name, "developer": developer, "executable": "true",
            "added": now - (60 + 9 * position) * DAY, "last_played": 0 if days is None else now - days * DAY - position,
            "hidden": False, "version": 1.5, "favorite": name in FAVORITES,
            "collections": sorted(title for title, games in COLLECTIONS.items() if name in games),
        }
        (root / f"games/{game_id}.json").write_text(json.dumps(game))
        cover(name, colors, draw).save(root / f"covers/{game_id}.tiff")
        wide(name, colors, draw).save(root / f"art/{game_id}", "JPEG", quality=92)
        steam_id = game_id.removeprefix("steam_") if source == "steam" else str(9100000 + position)
        apps[steam_id] = {"date": now, "tier": tier, "reports": reports}
        names[name.lower()] = {"date": now, "steam_id": steam_id if tier else None}
        sessions.append(json.dumps({"game_id": game_id, "start": now, "seconds": int(hours * 3600)}))
    (root / "cache/protondb.json").write_text(json.dumps({"apps": apps, "names": names}))
    (root / "playtime.jsonl").write_text("\n".join(sessions) + "\n")
    (steam / "steamapps/libraryfolders.vdf").write_text("")


main()
