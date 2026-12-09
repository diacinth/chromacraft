# -*- coding: utf-8 -*-
"""生成内嵌 CJK 子集字体 assets/ui_font.ttf
字体源：Noto Sans CJK SC（= 思源黑体，Adobe/Google 联合开发，SIL OFL 1.1，可自由再分发）。
仅保留界面所需字符（ASCII + 符号 + 全部源码中出现的非 ASCII 字符）。
重新生成: python tools/gen_font_subset.py
（可选参数：字体文件路径，默认取 noto-cjk-main/android 下的可变字体 TTC）
"""
import re
import sys
from pathlib import Path

from fontTools import subset
from fontTools.ttLib import TTFont
from fontTools.varLib import instancer

ROOT = Path(__file__).resolve().parent.parent
DEFAULT_SRC = ROOT / "noto-cjk-main" / "android" / "NotoSansCJK-wght-400-900.ttf.ttc"
SRC_FONT = Path(sys.argv[1]) if len(sys.argv) > 1 else DEFAULT_SRC
FONT_NUMBER = 3  # TTC 内序号：0=HK 1=JP 2=KR 3=SC(简体中文) 4=TC
WEIGHT = 500  # Medium：补偿 Noto Regular 比雅黑略细的观感，小字号更清晰
OUT_FONT = ROOT / "assets" / "ui_font.ttf"

# 1. 收集源码中实际用到的全部非 ASCII 字符（含中文、emoji、特殊符号）
chars = set()
for rs in (ROOT / "src").rglob("*.rs"):
    text = rs.read_text(encoding="utf-8")
    chars.update(ch for ch in text if ord(ch) > 0x7F)

# 2. 追加常用标点区（CJK 标点 U+3000-303F、全角形式 U+FF00-FFEF）与通用标点/符号
chars.update(chr(c) for c in range(0x3000, 0x3040))
chars.update(chr(c) for c in range(0xFF00, 0xFFF0))
chars.update("…—–‘’“”•·°±×÷™©®←↑→↓✓✗")

# 3. ASCII 全集（数字/字母/常用符号，保证界面与颜色格式串完整渲染）
chars.update(chr(c) for c in range(0x20, 0x7F))

unicodes = sorted(ord(c) for c in chars)
print(f"subset chars: {len(unicodes)}")

# 4. 加载 TTC 中的 SC 字体；若为可变字体则先实例化为静态 Medium
#    （egui 的 ab_glyph 按默认实例渲染、不应用 wght 轴，必须提前固化字重）
font = TTFont(str(SRC_FONT), fontNumber=FONT_NUMBER)
if "fvar" in font:
    print(f"instancing variable font: wght={WEIGHT}")
    font = instancer.instantiateVariableFont(font, {"wght": WEIGHT}, inplace=True)

# 5. OFL 合规：子集属 Modified Version，不得使用保留字体名 'Source' 作主名，
#    且需保留原版权声明 + OFL 许可（随包附 assets/OFL.txt）。此处改写命名表：
name = font["name"]
family = "ChromaCraft UI"
subfamily = "Medium"
full = f"{family} {subfamily}"
ps = "ChromaCraftUI-Medium"
copyright_orig = name.getDebugName(0) or ""
for name_id, value in {
    1: family,
    2: subfamily,
    3: f"{ps};ChromaCraft",
    4: full,
    6: ps,
    16: family,
    17: subfamily,
}.items():
    name.setName(value, name_id, 3, 1, 0x409)
name.setName(
    copyright_orig + " Subset and instanced for ChromaCraft Color Picker.",
    0, 3, 1, 0x409,
)
name.setName(
    "This Font Software is licensed under the SIL Open Font License, Version 1.1. "
    "Full license text is bundled as OFL.txt.",
    13, 3, 1, 0x409,
)
name.setName("https://openfontlicense.org", 14, 3, 1, 0x409)
# 清掉其余语言/平台的旧命名记录（避免残留 Noto/Source 主名），
# 以及可变字体残留的 PostScript 变体名（nameID 25/257/267）
name.names = [
    r for r in name.names
    if r.platformID == 3 and r.langID == 0x409 and r.nameID not in (25, 257, 267)
]

# 6. 子集化
options = subset.Options()
options.layout_features = ["*"]
options.name_IDs = ["*"]
options.notdef_outline = True
options.drop_tables += ["FFTM"]
subsetter = subset.Subsetter(options=options)
subsetter.populate(unicodes=unicodes)
subsetter.subset(font)
subset.save_font(font, str(OUT_FONT), options)
print(f"saved: {OUT_FONT} ({OUT_FONT.stat().st_size / 1024:.1f} KB)")