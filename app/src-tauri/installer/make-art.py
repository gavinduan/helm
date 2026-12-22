# -*- coding: utf-8 -*-
"""生成 Helm 的品牌位图：NSIS 安装向导用的两张位图 + 应用图标各尺寸。

  header.bmp   150x57   安装向导页眉（青柠圆点 + HELM 字标）
  welcome.bmp  164x314  安装/卸载向导欢迎页侧栏（青柠方块 H + HELM）
  icons/       32/128/256/512 PNG + icon.ico（16–256 多尺寸）+ icon.png

图标规范来自 docs/DESIGN.md §7.5「应用图标」：圆角方块 + 字母 H、酸橙绿渐变、
1px 内高光、不用 emoji。这里用 Pillow 2× 超采样画：青柠渐变圆角方块里一个
几何圆角 H（深色 --bg），小尺寸下比字体的 H 更清楚。

只在需要重画品牌图时手动跑（在 helm/app/src-tauri/installer 下）：
    python make-art.py
依赖 Pillow；字体用 Windows 自带的 Bahnschrift / 微软雅黑 / Consolas。
"""
import json
from pathlib import Path
from PIL import Image, ImageChops, ImageDraw, ImageFont

HERE = Path(__file__).resolve().parent
ICONS = HERE.parent / "icons"
VERSION = json.loads((HERE.parent / "tauri.conf.json").read_text(encoding="utf-8"))["version"]

BG = (5, 6, 10)
BG2 = (10, 13, 22)
LIME = (201, 255, 99)
LIME_TOP = (216, 255, 132)   # #d8ff84 图标渐变上端
LIME_BOT = (184, 238, 78)    # #b8ee4e 图标渐变下端
CORE = (5, 8, 12)            # 图标里的 H，比 --bg 略冷
CYAN = (111, 231, 255)
TEXT = (236, 241, 226)
MUTED = (138, 147, 165)
FAINT = (90, 98, 117)

FONT_DIR = Path(r"C:\Windows\Fonts")
BAHN = FONT_DIR / "bahnschrift.ttf"
MSYH = FONT_DIR / "msyh.ttc"
MONO = FONT_DIR / "consola.ttf"


def tracked(draw, x, y, text, font, fill, tracking=0.0):
    for ch in text:
        draw.text((x, y), ch, font=font, fill=fill)
        x += draw.textlength(ch, font=font) + tracking
    return x


def gradient_rgb(w, h, top, bottom):
    img = Image.new("RGB", (w, h), top)
    d = ImageDraw.Draw(img)
    for yy in range(h):
        t = yy / max(1, h - 1)
        c = tuple(round(top[i] + (bottom[i] - top[i]) * t) for i in range(3))
        d.line([(0, yy), (w, yy)], fill=c)
    return img


def helm_tile(size, ss=4):
    """青柠圆角方块 + 几何 H，返回 size×size 的 RGBA 图。ss 为超采样倍数。"""
    S = size * ss
    R = round(0.222 * S)
    # 竖向渐变（逐行）
    grad = Image.new("RGBA", (S, S), LIME_TOP + (255,))
    gd = ImageDraw.Draw(grad)
    for y in range(S):
        t = y / (S - 1)
        c = tuple(round(LIME_TOP[i] + (LIME_BOT[i] - LIME_TOP[i]) * t) for i in range(3))
        gd.line([(0, y), (S - 1, y)], fill=c + (255,))
    mask = Image.new("L", (S, S), 0)
    ImageDraw.Draw(mask).rounded_rectangle((0, 0, S - 1, S - 1), radius=R, fill=255)
    out = Image.new("RGBA", (S, S), (0, 0, 0, 0))
    out.paste(grad, (0, 0), mask)

    # 几何 H：两根圆角竖笔 + 一根横杠，整体居中
    d = ImageDraw.Draw(out)
    sw = round(0.112 * S)   # 竖笔宽
    hh = round(0.500 * S)   # H 高
    gap = round(0.236 * S)  # 两竖笔间距
    top = (S - hh) // 2
    left = (S - (2 * sw + gap)) // 2
    right = left + sw + gap
    cr = round(0.028 * S)
    ink = CORE + (255,)
    d.rounded_rectangle((left, top, left + sw - 1, top + hh - 1), radius=cr, fill=ink)
    d.rounded_rectangle((right, top, right + sw - 1, top + hh - 1), radius=cr, fill=ink)
    bar_h = round(0.105 * S)
    bar_top = (S - bar_h) // 2
    d.rounded_rectangle((left + sw // 2, bar_top, right + sw // 2, bar_top + bar_h - 1), radius=round(cr * 0.5), fill=ink)

    # 1px 内高光：上亮下淡（DESIGN §7.5）。小尺寸下会被缩掉，不碍事。
    inset = round(0.013 * S)
    hi = Image.new("RGBA", (S, S), (0, 0, 0, 0))
    ImageDraw.Draw(hi).rounded_rectangle(
        (inset, inset, S - 1 - inset, S - 1 - inset),
        radius=R - inset, outline=(255, 255, 255, 150), width=max(2, round(0.008 * S)),
    )
    ramp = Image.linear_gradient("L").resize((S, S))  # 上黑下白
    ramp = ramp.point(lambda v: int(255 * (0.12 + 0.88 * (1 - v / 255.0))))
    hi.putalpha(ImageChops.multiply(hi.getchannel("A"), ramp))
    out = Image.alpha_composite(out, hi)
    return out.resize((size, size), Image.LANCZOS)


def header():
    w, h = 150, 57
    img = gradient_rgb(w, h, BG, BG2)
    d = ImageDraw.Draw(img)
    font = ImageFont.truetype(str(BAHN), 19)
    # 左侧青柠圆点 + 字标，右侧留白给 MUI 的标题文字区
    d.ellipse((14, 24, 20, 30), fill=LIME)
    tracked(d, 27, 16, "HELM", font, TEXT, 2.6)
    small = ImageFont.truetype(str(MONO), 7)
    tracked(d, 28, 40, "PC CONTROL", small, CYAN, 1.1)
    img.save(HERE / "header.bmp", "BMP")


def welcome():
    w, h = 164, 314
    img = gradient_rgb(w, h, (4, 5, 9), (10, 14, 24)).convert("RGBA")
    d = ImageDraw.Draw(img)
    # 顶部标识：与应用图标同一个青柠方块 H
    tile = helm_tile(42, ss=8)
    img.alpha_composite(tile, (22, 34))
    d = ImageDraw.Draw(img)
    # 字标
    wf = ImageFont.truetype(str(BAHN), 31)
    tracked(d, 21, 96, "HELM", wf, TEXT + (255,), 5.2)
    # 细线 + 中文主张
    d.rectangle((22, 146, 60, 148), fill=LIME + (255,))
    tf = ImageFont.truetype(str(MSYH), 13)
    d.text((22, 160), "个人 PC 控制中心", font=tf, fill=MUTED + (255,))
    sf = ImageFont.truetype(str(MSYH), 10)
    d.text((22, 184), "开机第一屏", font=sf, fill=FAINT + (255,))
    # 底部版本号
    vf = ImageFont.truetype(str(MONO), 10)
    d.text((22, 282), "v" + VERSION, font=vf, fill=MUTED + (255,))
    # 右下角一截青色刻度线，呼应及时钟的等宽感
    d.rectangle((22, 262, 142, 263), fill=(22, 28, 40, 255))
    d.rectangle((22, 262, 54, 263), fill=CYAN + (255,))
    img.convert("RGB").save(HERE / "welcome.bmp", "BMP")


def icons():
    """应用图标全套：1024 母版（RGBA，不落盘）→ PNG 各尺寸 + icon.ico。"""
    assert BAHN.exists(), "缺少字体 " + str(BAHN)
    master = helm_tile(1024, ss=2)
    ICONS.mkdir(exist_ok=True)
    for name, size in [("32x32.png", 32), ("128x128.png", 128), ("256x256.png", 256),
                       ("512x512.png", 512), ("icon.png", 256)]:
        im = helm_tile(size, ss=max(2, 1024 // size)) if size <= 512 else master
        im.save(ICONS / name, "PNG", optimize=True)
    # ICO：Pillow 从 256 的 RGBA 生成各尺寸帧；16/24/32 靠抗锯齿保住 H 的两根竖笔
    ico_base = helm_tile(256, ss=4)
    ico_base.save(ICONS / "icon.ico", format="ICO",
                  sizes=[(16, 16), (24, 24), (32, 32), (48, 48), (64, 64), (128, 128), (256, 256)])
    # 留一份 512 母版在安装包素材目录？不——图标只在 icons/ 里有一份。


if __name__ == "__main__":
    header()
    welcome()
    icons()
    print("wrote", HERE / "header.bmp", HERE / "welcome.bmp", "and", ICONS)
