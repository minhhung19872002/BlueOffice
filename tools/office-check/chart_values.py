"""One presentation and document for each value of each enumeration of a chart part (ECMA-376 Part 1,
21.2.3), made from the files of `check.ps1 -Generate`. Usage: chart_values.py <charts dir> <out dir>"""
import os
import re
import sys
import zipfile

SRC, OUT = sys.argv[1:3]
os.makedirs(OUT, exist_ok=True)
POSITIONS = "bestFit b ctr inBase inEnd l outEnd r t".split()
UNITS = ("hundreds thousands tenThousands hundredThousands millions tenMillions "
         "hundredMillions billions trillions").split()


def make(kind, name, change, exts=("pptx", "docx")):
    """`kind`.<ext> with `change` applied to its chart part, as `kind`-`name`.<ext>."""
    for ext in exts:
        src = zipfile.ZipFile(os.path.join(SRC, f"{kind}.{ext}"))
        with zipfile.ZipFile(os.path.join(OUT, f"{kind}-{name}.{ext}"), "w", zipfile.ZIP_DEFLATED) as out:
            for item in src.namelist():
                data = src.read(item)
                if re.search(r"charts/chart[^/]*\.xml$", item):
                    data = change(data.decode()).encode()
                out.writestr(item, data)


def values(kind, tag, words):
    """Every `c:tag` with each of the words."""
    for v in words.split():
        make(kind, f"{tag}-{v}", lambda s: re.sub(rf'<c:{tag} val="[^"]*"/>', f'<c:{tag} val="{v}"/>', s))


def before(kind, name, at, xml):
    make(kind, name, lambda s: s.replace(at, xml + at, 1))


def position(v):
    head = (r"(<c:dLbls>)(?!<c:dLbl>)(<c:numFmt[^>]*/>)?(<c:spPr>.*?</c:spPr>)?(<c:txPr>.*?</c:txPr>)?"
            r"(<c:dLblPos[^>]*/>)?<c:showLegendKey")
    return lambda s: re.sub(head, rf'\1\2\3\4<c:dLblPos val="{v}"/><c:showLegendKey', s)


for kind in ("column", "column3D"):
    values(kind, "grouping", "clustered standard stacked percentStacked")
for kind in ("line", "area"):
    values(kind, "grouping", "clustered standard stacked percentStacked")
for v in ("auto", "pos", "val", "percent"):
    before("pieOfPie", f"split-{v}", "<c:secondPieSize", f'<c:splitType val="{v}"/><c:splitPos val="2"/>')
before("pieOfPie", "split-cust", "<c:secondPieSize",
       '<c:splitType val="cust"/><c:custSplit><c:secondPiePt val="1"/></c:custSplit>')
values("pieOfPie", "ofPieType", "pie bar")
values("radar", "radarStyle", "standard marker filled")
values("scatterLinesMarker", "scatterStyle", "none line lineMarker marker smooth smoothMarker")
for v in "box cylinder cone coneToMax pyramid pyramidToMax".split():
    make("column3D", f"shape-{v}", lambda s: re.sub(
        r'(<c:gapWidth val="\d+"/>)(<c:shape val="\w+"/>)?', rf'\1<c:shape val="{v}"/>', s, count=1))
values("column", "majorTickMark", "cross in out none")
values("column", "minorTickMark", "cross in out none")
values("column", "tickLblPos", "high low nextTo none")
values("column", "crosses", "autoZero min max")
values("column", "crossBetween", "between midCat")
values("column", "orientation", "minMax maxMin")
values("column", "lblAlgn", "ctr l r")
values("column", "dispBlanksAs", "gap span zero")
values("column", "legendPos", "b l r t tr")
values("column", "trendlineType", "linear exp log power")
values("column", "errBarType", "both plus minus")
values("column", "errValType", "fixedVal percentage stdDev stdErr cust")
values("scatter", "errDir", "x y")
values("lineMarker", "symbol", "auto circle dash diamond dot none picture plus square star triangle x")
for v in UNITS:
    make("column", f"unit-{v}", lambda s: re.sub(
        r'(<c:crossBetween val="\w+"/>)(<c:majorUnit[^>]*/>)?',
        rf'\1<c:dispUnits><c:builtInUnit val="{v}"/><c:dispUnitsLbl/></c:dispUnits>', s, count=1))
for v in ("w", "area"):
    make("bubble", f"size-{v}", lambda s: s.replace(
        '<c:showNegBubbles val="0"/>', f'<c:showNegBubbles val="0"/><c:sizeRepresents val="{v}"/>'))
for kind in ("column stackedColumn bar line area pie pieOfPie doughnut scatter bubble radar radarFilled "
             "stock column3D pie3D area3D line3D").split():
    for v in POSITIONS:
        make(kind, f"pos-{v}", position(v), ("pptx",))
print(len(os.listdir(OUT)), "files")
