"""The made-up shared folder of the story film's afternoon (stories 21 to 23): QA's screen recording
of the checkout spinning (bug-1208.mp4, at 9:02) and the CDN's service level report, whose page 3
gives the upstream timeout of 3 s (cdn-sla-report.pdf). Nothing in them is of a real company.

    python tools/promo/story-share.py OUT_DIR

Needs matplotlib, and ffmpeg on PATH. The files are the same at every run.
"""

import subprocess
import sys
import tempfile
from pathlib import Path

import matplotlib

matplotlib.use("Agg")
import matplotlib.pyplot as plt  # noqa: E402
from matplotlib.backends.backend_pdf import PdfPages  # noqa: E402
from matplotlib.patches import Arc, FancyBboxPatch  # noqa: E402

FPS = 12
SECONDS = 6
VIDEO_INCHES = (9.6, 5.4)
VIDEO_DPI = 100
SPIN_DEGREES = 30
FIRST_SECOND = 14  # the recording starts at 09:02:14
PAGE_INCHES = (8.27, 11.69)  # A4

INK = "#1f2933"
MUTED = "#7b8794"
ACCENT = "#3e7bfa"
WARN = "#c0392b"

# The report's pages: a title and its lines (label, value); a value marked with "!" is the one QA found.
PAGES: list[tuple[str, list[tuple[str, str]]]] = [
    (
        "EdgeLine CDN · Service level report",
        [
            ("Customer", "Shop (order-api, checkout)"),
            ("Period", "November 2026"),
            ("Prepared by", "EdgeLine customer success"),
        ],
    ),
    (
        "1. Availability",
        [("Edge availability", "99.995 %"), ("Origin reachability", "99.97 %"), ("Credits due", "none")],
    ),
    (
        "2. Origin (upstream) settings",
        [
            ("Upstream timeout", "3 s !"),
            ("Retries on timeout", "1"),
            ("Connections per edge to origin", "up to 64"),
            ("Health check", "every 10 s"),
        ],
    ),
    (
        "3. Contacts",
        [("Support", "support@edgeline.example"), ("Account manager", "Lin Hai")],
    ),
]


def frame(at: int, out: Path) -> None:
    """Draws picture `at` of the recording into out: the checkout page, its spinner turned `at` steps."""
    figure = plt.figure(figsize=VIDEO_INCHES, dpi=VIDEO_DPI)
    axes = figure.add_axes((0, 0, 1, 1))
    axes.set_xlim(0, 96)
    axes.set_ylim(0, 54)
    axes.axis("off")
    axes.add_patch(FancyBboxPatch((0, 48), 96, 6, boxstyle="square", color="#f5f7fa"))
    axes.text(3, 51, "Shop  ·  Checkout", fontsize=15, color=INK, va="center", weight="bold")
    for row, (name, price) in enumerate([("Desk lamp", "¥189.00"), ("USB-C cable ×2", "¥58.00"), ("Shipping", "¥81.00")]):
        axes.text(8, 40 - row * 4, name, fontsize=12, color=INK)
        axes.text(50, 40 - row * 4, price, fontsize=12, color=INK, ha="right")
    axes.text(8, 26, "Total", fontsize=13, color=INK, weight="bold")
    axes.text(50, 26, "¥328.00", fontsize=13, color=INK, weight="bold", ha="right")
    axes.add_patch(FancyBboxPatch((8, 14), 42, 6, boxstyle="round,pad=0.4", color="#b8c4d6"))
    axes.text(29, 17, "Paying…", fontsize=13, color="white", ha="center", va="center")
    start = -at * SPIN_DEGREES
    axes.add_patch(Arc((75, 30), 12, 12, theta1=start, theta2=start + 270, color=ACCENT, linewidth=5))
    axes.text(75, 18, "Processing payment", fontsize=12, color=MUTED, ha="center")
    second = FIRST_SECOND + at // FPS
    axes.text(94, 2, f"QA · 09:02:{second:02d}", fontsize=10, color=MUTED, ha="right")
    figure.savefig(out)
    plt.close(figure)


def video(out: Path) -> None:
    """Writes the recording: SECONDS at FPS, H.264."""
    with tempfile.TemporaryDirectory() as frames:
        for at in range(FPS * SECONDS):
            frame(at, Path(frames) / f"frame-{at:03d}.png")
        command = ["ffmpeg", "-v", "error", "-y", "-framerate", str(FPS), "-i", str(Path(frames) / "frame-%03d.png")]
        subprocess.run([*command, "-c:v", "libx264", "-pix_fmt", "yuv420p", str(out)], check=True)


def report(out: Path) -> None:
    """Writes the report, one page for each of PAGES."""
    with PdfPages(out, metadata={"Title": PAGES[0][0], "CreationDate": None, "ModDate": None}) as pdf:
        for number, (title, lines) in enumerate(PAGES, start=1):
            figure = plt.figure(figsize=PAGE_INCHES)
            figure.text(0.08, 0.9, title, fontsize=28, color=INK, weight="bold")
            for row, (label, value) in enumerate(lines):
                found = value.endswith("!")
                y = 0.8 - row * 0.07
                figure.text(0.08, y, label, fontsize=20, color=MUTED)
                figure.text(0.62, y, value.rstrip(" !"), fontsize=20, color=WARN if found else INK, weight="bold" if found else "normal")
            figure.text(0.5, 0.05, f"page {number} of {len(PAGES)}", fontsize=14, color=MUTED, ha="center")
            pdf.savefig(figure)
            plt.close(figure)


def main() -> None:
    """Writes bug-1208.mp4 and cdn-sla-report.pdf into the folder named first."""
    folder = Path(sys.argv[1])
    folder.mkdir(parents=True, exist_ok=True)
    video(folder / "bug-1208.mp4")
    report(folder / "cdn-sla-report.pdf")


if __name__ == "__main__":
    main()
