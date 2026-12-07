# /// script
# dependencies = ["riptoken"]
# ///
import sys

import riptoken

encoding = riptoken.get_encoding("o200k_base")
paths = sys.argv[1:]
counts = [len(encoding.encode_ordinary(open(path).read())) for path in paths]
for path, count in zip(paths, counts):
    print(f"{count}\t{path}")
if len(counts) == 2 and counts[0]:
    saved = counts[0] - counts[1]
    print(f"saved {saved} ({saved / counts[0]:.0%})")
