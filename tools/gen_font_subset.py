# -*- coding: utf-8 -*-
"""Generate the embedded CJK subset font assets/ui_font.ttf
Source: Noto Sans CJK SC (a.k.a. Source Han Sans, by Adobe/Google, SIL OFL 1.1,
freely redistributable).
Keeps only the characters the UI needs (ASCII + symbols + every non-ASCII
character appearing in the source code).
Regenerate: python tools/gen_font_subset.py
(optional argument: font file path; defaults to the variable-font TTC under
noto-cjk-main/android)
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
FONT_NUMBER = 3  # Index inside the TTC: 0=HK 1=JP 2=KR 3=SC (Simplified Chinese) 4=TC
WEIGHT = 500  # Medium: slightly heavier than Regular for clearer small-size rendering
OUT_FONT = ROOT / "assets" / "ui_font.ttf"

# 1. Collect every non-ASCII character actually used in the source (Chinese, emoji, symbols)
chars = set()
for rs in (ROOT / "src").rglob("*.rs"):
    text = rs.read_text(encoding="utf-8")
    chars.update(ch for ch in text if ord(ch) > 0x7F)

# 2. Add common punctuation ranges (CJK U+3000-303F, fullwidth forms U+FF00-FFEF)
#    plus general punctuation/symbols
chars.update(chr(c) for c in range(0x3000, 0x3040))
chars.update(chr(c) for c in range(0xFF00, 0xFFF0))
chars.update("…—–‘’“”•·°±×÷™©®←↑→↓✓✗")

# 3. Full ASCII (digits/letters/common symbols so UI and color format strings render completely)
chars.update(chr(c) for c in range(0x20, 0x7F))

unicodes = sorted(ord(c) for c in chars)
print(f"subset chars: {len(unicodes)}")

# 4. Load the SC face from the TTC; instantiate variable fonts to static Medium
#    (egui's ab_glyph renders the default instance and ignores the wght axis,
#    so the weight must be baked in beforehand)
font = TTFont(str(SRC_FONT), fontNumber=FONT_NUMBER)
if "fvar" in font:
    print(f"instancing variable font: wght={WEIGHT}")
    font = instancer.instantiateVariableFont(font, {"wght": WEIGHT}, inplace=True)

# 5. OFL compliance: the subset is a Modified Version and must not use the
#    reserved name 'Source' as its primary name; the original copyright and the
#    OFL license must be kept (bundled as assets/OFL.txt). Rewrite the name table:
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
# Drop old name records for other languages/platforms (no leftover Noto/Source
# primary names) and PostScript variation names from the variable font (nameID 25/257/267)
name.names = [
    r for r in name.names
    if r.platformID == 3 and r.langID == 0x409 and r.nameID not in (25, 257, 267)
]

# 6. Subset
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