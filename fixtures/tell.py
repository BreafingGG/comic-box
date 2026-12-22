"""Shows the end of a log as a note on the GitHub run, so a failure can be read without signing in."""
import re, sys
lines = [re.sub(r"\x1b\[[0-9;]*m", "", l.rstrip()) for l in open(sys.argv[1], encoding="utf-8", errors="replace")]
errors = [i for i, l in enumerate(lines) if re.search(r"\berror\b|undefined symbol|unable to find|FAILURE|^e: |What went wrong", l, re.I)]
picked = sorted({j for i in errors[:25] for j in range(i, min(len(lines), i + 4))} | set(range(max(0, len(lines) - 15), len(lines))))
print("::error title=Log::" + "\n".join(lines[i] for i in picked)[-3900:].replace("%", "%25").replace("\n", "%0A"))
