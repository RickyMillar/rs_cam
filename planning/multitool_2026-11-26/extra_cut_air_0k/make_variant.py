"""Copy a project TOML and set `enabled = false` on the named toolpath ids.
Use: make_variant.py <in.toml> <out.toml> <id> [<id> ...]"""
import sys
src, dst, ids = sys.argv[1], sys.argv[2], {int(x) for x in sys.argv[3:]}
lines = open(src).read().split('\n')
done = set()
for i, line in enumerate(lines):
    if line.strip() == '[[setups.toolpaths]]' and lines[i + 1].startswith('id = '):
        tid = int(lines[i + 1].split('=')[1])
        if tid in ids:
            # the first `enabled =` after the id line is the toolpath's own
            for j in range(i + 2, i + 6):
                if lines[j].startswith('enabled = '):
                    lines[j] = 'enabled = false'
                    done.add(tid)
                    break
assert done == ids, (done, ids)
open(dst, 'w').write('\n'.join(lines))
print('disabled', sorted(done), '->', dst)
