#!/usr/bin/env python3
# buzzs-rust-php-project - Copyright (c) 2025-2026 David Buzz <davidbuzz@gmail.com>
# Licensed under the BSD-3-Clause, the license PHP master uses; see LICENSE.
"""How wide the executed code is: the 64-byte lines of machine code that carry half, 90%
and 99% of a profile's instructions, and the functions the hot lines belong to.

A first-level instruction cache holds 32-48 KB. What matters for it is not the size of
the executable but how much distinct code a request keeps running through.

Usage: hotset.py PROFILE [SHARE [TOP]]
  PROFILE  a callgrind profile taken with --dump-instr=yes (of warm requests: see
           perf/bench/cycles.sh for how a server is run under callgrind)
  SHARE    the share of instructions that defines the hot set (default 0.9)
  TOP      how many functions to list (default 25)

8 Dec 2026, one round of four WordPress pages: ours 30 / 256 / 762 KB for 50 / 90 / 99%
(the 90% set in 652 functions), /usr/bin/php8.5 9 / 71 / 230 KB (298 functions).
"""
import collections
import re
import sys


def read(path):
    """Instructions per 64-byte line of code, and the function each line belongs to."""
    cost = collections.Counter()
    owner = {}
    names = {}
    fn = '?'
    addr = 0
    npos = 1
    body = skip = False
    with open(path, errors='replace') as f:
        for l in f:
            if not body:
                if l.startswith('positions:'):
                    if l.split()[1] != 'instr':
                        sys.exit('hotset: %s was not taken with --dump-instr=yes' % path)
                    npos = len(l.split()) - 1
                body = l.startswith('events:')
                continue
            c = l[0]
            if c in 'fco' and '=' in l.split(' ', 1)[0]:
                # Names are given once, `(id) name`, and by `(id)` afterwards.
                m = re.match(r'c?fn=\((\d+)\)(?: (.*))?', l.rstrip('\n'))
                if m:
                    if m.group(2):
                        names[m.group(1)] = m.group(2)
                    if c == 'f':
                        fn = names.get(m.group(1), '?')
                elif l.startswith('calls='):
                    skip = True     # the next line is the call's inclusive cost
                continue
            if not (c.isdigit() or c in '+-*'):
                continue
            p = l.split()
            if len(p) < npos + 1:
                continue
            s = p[0]
            if s[0] == '+':
                addr += int(s[1:], 0)
            elif s[0] == '-':
                addr -= int(s[1:], 0)
            elif s != '*':
                addr = int(s, 0)
            if skip:
                skip = False
                continue
            cost[addr >> 6] += int(p[npos])
            owner.setdefault(addr >> 6, fn)
    return cost, owner


def main():
    if len(sys.argv) < 2:
        sys.exit(__doc__)
    share = float(sys.argv[2]) if len(sys.argv) > 2 else 0.9
    top = int(sys.argv[3]) if len(sys.argv) > 3 else 25
    cost, owner = read(sys.argv[1])
    total = sum(cost.values())
    ranked = cost.most_common()
    marks, out, acc, mi = [0.5, 0.9, 0.99, 1.0], [], 0, 0
    for i, (_, x) in enumerate(ranked):
        acc += x
        while mi < len(marks) and acc >= marks[mi] * total:
            out.append('%d%% in %.0f KB' % (marks[mi] * 100, (i + 1) * 64 / 1024))
            mi += 1
    print('%.0fM instructions: %s' % (total / 1e6, ', '.join(out)))
    lines, ir, acc, n = collections.Counter(), collections.Counter(), 0, 0
    for line, x in ranked:
        if acc >= share * total:
            break
        acc += x
        n += 1
        lines[owner[line]] += 1
        ir[owner[line]] += x
    print('the %d%% set: %.0f KB in %d functions' % (share * 100, n * 64 / 1024, len(lines)))
    for f, k in lines.most_common(top):
        print('%6.1f KB  %7.1fM  %s' % (k * 64 / 1024, ir[f] / 1e6, re.sub(r"'\d+$", '', f)[:100]))


if __name__ == '__main__':
    main()
