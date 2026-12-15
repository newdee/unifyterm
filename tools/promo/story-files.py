"""The made-up files of the story film's afternoon (story 24, 13:30): the latency chart of the day so
far, and the agent's report. The fix is not out yet (it ships at story 29). Nothing in them is of a
real service.

    python tools/promo/story-files.py OUT_DIR
"""

import sys
from pathlib import Path

import matplotlib

matplotlib.use("Agg")
import matplotlib.pyplot as plt  # noqa: E402

# Minutes from 01:00 to 13:30; p99 latency of the order service in milliseconds.
START_MINUTE = 60
END_MINUTE = 13 * 60 + 30
INCIDENT_MINUTE = 2 * 60 + 10
STEP_MINUTES = 5
NORMAL_MS = 180
INCIDENT_MS = 3100

REPORT = """# Order delays since 2:10

## What happened

At 2:10 the nightly deploy shipped PR #812, which lowered the order service's
connection pool from 50 to 5. Under the morning's load, requests wait for a
connection, then time out on the payment gateway after 3 s.

## Evidence

- `latency.png`: p99 from 180 ms to over 3 s at 2:10, still there at 13:30.
- `bug-1208.mp4`: the checkout spinner, recorded by QA at 9:02.
- The CDN's SLA report, page 3: the upstream timeout is 3 s.

## Fix

PR #815 (open) sets the pool back to 50 and adds a test that fails below 20.
"""


def chart(out: Path) -> None:
    """Draws the p99 latency of the day into out."""
    minutes = list(range(START_MINUTE, END_MINUTE, STEP_MINUTES))
    p99 = [INCIDENT_MS + (m % 30) * 8 if m >= INCIDENT_MINUTE else NORMAL_MS + (m % 20) * 2 for m in minutes]
    hours = [m / 60 for m in minutes]
    figure, axes = plt.subplots(figsize=(8, 4.5), dpi=120)
    axes.plot(hours, p99, color="#c0392b", linewidth=2)
    axes.axvline(INCIDENT_MINUTE / 60, color="#888888", linestyle="--")
    axes.text(INCIDENT_MINUTE / 60 + 0.1, 2600, "PR #812 deployed", color="#555555")
    axes.set_title("order-api p99 latency")
    axes.set_xlabel("hour")
    axes.set_ylabel("ms")
    axes.grid(alpha=0.3)
    figure.tight_layout()
    figure.savefig(out)


def main() -> None:
    """Writes latency.png and report.md into the folder named first."""
    folder = Path(sys.argv[1])
    folder.mkdir(parents=True, exist_ok=True)
    chart(folder / "latency.png")
    (folder / "report.md").write_text(REPORT, encoding="utf-8")


if __name__ == "__main__":
    main()
