"""Count the rows of docs/parity/word-comparison.md by status (per section and in total)."""
import pathlib
import sys

STATUSES = ["Có", "Một phần", "Chưa", "Cố ý khác", "Ngoài phạm vi"]
path = pathlib.Path(__file__).resolve().parent.parent / "docs" / "parity" / "word-comparison.md"
section = None
counts: dict[str, dict[str, int]] = {}
for line in path.read_text(encoding="utf-8").splitlines():
    if line.startswith("## "):
        section = line[3:].strip()
    elif line.startswith("|") and section and not section.startswith("Tổng") and not line.startswith("|---"):
        cells = [c.strip() for c in line.strip("|").split("|")]
        if len(cells) >= 3 and cells[2] in STATUSES:
            counts.setdefault(section, dict.fromkeys(STATUSES, 0))[cells[2]] += 1
total = dict.fromkeys(STATUSES, 0)
out = sys.stdout
out.write("| Phần | " + " | ".join(STATUSES) + " | Hàng |\n|---|" + "---|" * (len(STATUSES) + 1) + "\n")
for name, c in counts.items():
    for k, v in c.items():
        total[k] += v
    out.write(f"| {name} | " + " | ".join(str(c[s]) for s in STATUSES) + f" | {sum(c.values())} |\n")
n = sum(total.values())
out.write("| **Tổng** | " + " | ".join(f"**{total[s]}**" for s in STATUSES) + f" | **{n}** |\n")
scored = n - total["Ngoài phạm vi"]
done = total["Có"] + total["Cố ý khác"] + 0.5 * total["Một phần"]
out.write(f"\nĐạt (Có + Cố ý khác + ½ Một phần, không tính Ngoài phạm vi): {done:g}/{scored} = {100 * done / scored:.0f} %\n")
