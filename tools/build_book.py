#!/usr/bin/env python3
"""Build docs/sepl-from-the-ground-up.pdf from docs/book/part1.md + part2.md.

Usage:  python3 tools/build_book.py

Needs only reportlab (pip install reportlab). The book's Markdown uses a
small, regular subset: #/##/### headings, ``` code fences, |-tables,
"- bullets, **bold**, `inline code` and --- rules.
"""

import os
import re
import sys

from reportlab.lib import colors
from reportlab.lib.enums import TA_CENTER
from reportlab.lib.pagesizes import A4
from reportlab.lib.styles import ParagraphStyle
from reportlab.lib.units import mm
from reportlab.platypus import (BaseDocTemplate, Frame, HRFlowable, KeepTogether,
                                PageBreak, PageTemplate, Paragraph, Spacer,
                                Table, TableStyle, NextPageTemplate)

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
SRC = [os.path.join(ROOT, "docs", "book", "part1.md"),
       os.path.join(ROOT, "docs", "book", "part2.md")]
OUT = os.path.join(ROOT, "docs", "sepl-from-the-ground-up.pdf")

TITLE = "SEPL from the Ground Up"
SUBTITLE = "A course on the Simple English Programming Language"


def esc(text):
    return (text.replace("&", "&amp;").replace("<", "&lt;")
                .replace(">", "&gt;"))


def inline(text):
    """Markdown inline -> reportlab paragraph markup."""
    text = esc(text)
    text = re.sub(r"\*\*(.+?)\*\*", r"<b>\1</b>", text)
    text = re.sub(r"`([^`]+)`",
                  r'<font face="Courier" size="8.7" color="#1a3d6d">\1</font>',
                  text)
    text = re.sub(r"(?<![\w*])\*([^*\n]+?)\*(?![\w*])", r"<i>\1</i>", text)
    return text


S = {
    "part": ParagraphStyle("part", fontName="Helvetica-Bold", fontSize=24,
                           leading=30, spaceAfter=8, textColor=colors.HexColor("#17324f")),
    "chapter": ParagraphStyle("chapter", fontName="Helvetica-Bold", fontSize=15,
                              leading=20, spaceBefore=14, spaceAfter=6,
                              textColor=colors.HexColor("#17324f")),
    "section": ParagraphStyle("section", fontName="Helvetica-Bold", fontSize=11.5,
                              leading=15, spaceBefore=10, spaceAfter=4,
                              textColor=colors.HexColor("#2a4d7f")),
    "body": ParagraphStyle("body", fontName="Helvetica", fontSize=9.8,
                           leading=14.2, spaceAfter=5),
    "bullet": ParagraphStyle("bullet", fontName="Helvetica", fontSize=9.8,
                             leading=14, leftIndent=14, bulletIndent=4,
                             spaceAfter=2.5),
    "code": ParagraphStyle("code", fontName="Courier", fontSize=8.6,
                           leading=11.6, backColor=colors.HexColor("#f3f5f7"),
                           borderColor=colors.HexColor("#d8dde3"),
                           borderWidth=0.6, borderPadding=(5, 7, 5, 7),
                           leftIndent=6, spaceBefore=4, spaceAfter=7),
    "cell": ParagraphStyle("cell", fontName="Helvetica", fontSize=9,
                           leading=12),
    "cellhead": ParagraphStyle("cellhead", fontName="Helvetica-Bold",
                               fontSize=9, leading=12,
                               textColor=colors.white),
    "cover": ParagraphStyle("cover", fontName="Helvetica-Bold", fontSize=30,
                            leading=36, alignment=TA_CENTER,
                            textColor=colors.HexColor("#17324f")),
    "coversub": ParagraphStyle("coversub", fontName="Helvetica", fontSize=13,
                               leading=18, alignment=TA_CENTER,
                               textColor=colors.HexColor("#4a5a6a")),
}


def cover_page():
    return [Spacer(1, 70 * mm),
            Paragraph(esc(TITLE), S["cover"]),
            Spacer(1, 6 * mm),
            Paragraph(esc(SUBTITLE), S["coversub"]),
            Spacer(1, 14 * mm),
            HRFlowable(width="40%", thickness=1, color=colors.HexColor("#17324f")),
            Spacer(1, 8 * mm),
            Paragraph("psychclerk/sepl", S["coversub"]),
            NextPageTemplate("body"),
            PageBreak()]


def build_table(rows):
    header = [Paragraph(inline(c), S["cellhead"]) for c in rows[0]]
    body = [[Paragraph(inline(c), S["cell"]) for c in r] for r in rows[1:]]
    t = Table([header] + body, hAlign="LEFT")
    t.setStyle(TableStyle([
        ("BACKGROUND", (0, 0), (-1, 0), colors.HexColor("#17324f")),
        ("ROWBACKGROUNDS", (0, 1), (-1, -1),
         [colors.white, colors.HexColor("#f3f6fa")]),
        ("GRID", (0, 0), (-1, -1), 0.4, colors.HexColor("#b9c2cc")),
        ("VALIGN", (0, 0), (-1, -1), "TOP"),
        ("LEFTPADDING", (0, 0), (-1, -1), 5),
        ("RIGHTPADDING", (0, 0), (-1, -1), 5),
        ("TOPPADDING", (0, 0), (-1, -1), 3),
        ("BOTTOMPADDING", (0, 0), (-1, -1), 3),
    ]))
    return t


def parse_markdown(text, story):
    lines = text.split("\n")
    i = 0
    while i < len(lines):
        line = lines[i]
        if line.startswith("```"):
            code = []
            i += 1
            while i < len(lines) and not lines[i].startswith("```"):
                code.append(lines[i])
                i += 1
            i += 1
            story.append(Paragraph(
                "<br/>".join(esc(c).replace(" ", "&nbsp;") for c in code)
                or "&nbsp;", S["code"]))
            continue
        if line.startswith("| ") or line.startswith("|-"):
            rows = []
            while i < len(lines) and lines[i].startswith("|"):
                cells = [c.strip() for c in lines[i].strip().strip("|").split("|")]
                if not all(re.fullmatch(r":?-+:?", c) for c in cells):
                    rows.append(cells)
                i += 1
            if rows:
                story.append(Spacer(1, 2))
                story.append(build_table(rows))
                story.append(Spacer(1, 6))
            continue
        if line.startswith("# "):
            if not isinstance(story[-1], PageBreak):
                story.append(PageBreak())
            story.append(Paragraph(inline(line[2:]), S["part"]))
            story.append(HRFlowable(width="100%", thickness=1.2,
                                    color=colors.HexColor("#17324f")))
            story.append(Spacer(1, 6))
        elif line.startswith("## "):
            story.append(Paragraph(inline(line[3:]), S["chapter"]))
        elif line.startswith("### "):
            story.append(Paragraph(inline(line[4:]), S["section"]))
        elif line.strip() == "---":
            story.append(Spacer(1, 4))
            story.append(HRFlowable(width="100%", thickness=0.6,
                                    color=colors.HexColor("#b9c2cc")))
            story.append(Spacer(1, 6))
        elif re.match(r"^- ", line):
            story.append(Paragraph(inline(line[2:]), S["bullet"],
                                   bulletText="\u2022"))
        elif line.strip():
            story.append(Paragraph(inline(line), S["body"]))
        i += 1


def on_page(canvas, doc):
    canvas.saveState()
    canvas.setFont("Helvetica", 8)
    canvas.setFillColor(colors.HexColor("#7a8694"))
    canvas.drawString(18 * mm, 285 * mm, TITLE)
    canvas.drawRightString(A4[0] - 18 * mm, 12 * mm, str(canvas.getPageNumber()))
    canvas.restoreState()


def main():
    story = cover_page()
    for path in SRC:
        with open(path, encoding="utf-8") as f:
            parse_markdown(f.read(), story)
    doc = BaseDocTemplate(OUT, pagesize=A4, title=TITLE, author="psychclerk/sepl",
                          leftMargin=18 * mm, rightMargin=18 * mm,
                          topMargin=16 * mm, bottomMargin=18 * mm,
                          pageTemplates=[
                              PageTemplate(id="cover",
                                           frames=[Frame(0, 0, A4[0], A4[1])]),
                              PageTemplate(id="body",
                                           frames=[Frame(18 * mm, 16 * mm,
                                                         A4[0] - 36 * mm,
                                                         A4[1] - 34 * mm)],
                                           onPage=on_page),
                          ])
    doc.build(story)
    print("wrote", OUT)


if __name__ == "__main__":
    main()
