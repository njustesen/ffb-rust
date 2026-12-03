#!/usr/bin/env python3
"""Resolve `game.rules` edition gates in a Rust step file (docs/FINISH_BACKLOG.md R4.2).

A step that serves several editions carries gates such as
`if game.rules == Rules::Bb2020 { .. } else { .. }`. When Java dispatches a class of its own for
an edition, the Rust twin is the serving file with every gate resolved to that edition, and the
serving file loses that edition's branches. Both are mechanical; this script does them.

    resolve_edition_gates.py IN.rs OUT.rs --is Bb2020     # the twin: rules == Bb2020 everywhere
    resolve_edition_gates.py IN.rs IN.rs  --not Bb2020    # the serving file: rules is never Bb2020

`--not` may be given several times. What cannot be simplified structurally is left as a
`true` / `false` literal and listed, to be finished by hand. The result is NOT a port: read it
against the Java class and the Java-to-Java diff (scripts/java_twin_diff.py) afterwards.
"""
import argparse
import io
import re
import sys

T, F = "\x01T\x01", "\x01F\x01"
CMP = re.compile(
    r"\b(?:game\.rules|self\.rules|params\.rules|g\.rules|rules)\s*(==|!=)\s*(?:ffb_model::enums::)?Rules::(Bb2016|Bb2020|Bb2025)\b")


def mask(src):
    """Return src with comments, strings and char literals replaced by spaces (same length)."""
    out = list(src)
    i, n = 0, len(src)

    def blank(a, b):
        for k in range(a, b):
            if out[k] != "\n":
                out[k] = " "

    while i < n:
        c = src[i]
        if src.startswith("//", i):
            j = src.find("\n", i)
            j = n if j < 0 else j
            blank(i, j)
            i = j
        elif src.startswith("/*", i):
            j = src.find("*/", i + 2)
            j = n if j < 0 else j + 2
            blank(i, j)
            i = j
        elif c == '"':
            j = i + 1
            while j < n and src[j] != '"':
                j += 2 if src[j] == "\\" else 1
            blank(i, min(j + 1, n))
            i = j + 1
        elif c == "r" and re.match(r'r#*"', src[i:i + 8]) and (i == 0 or not (src[i - 1].isalnum() or src[i - 1] == "_")):
            hashes = len(re.match(r"r(#*)", src[i:]).group(1))
            end = '"' + "#" * hashes
            j = src.find(end, i + 2 + hashes)
            j = n if j < 0 else j + len(end)
            blank(i, j)
            i = j
        elif c == "'":
            m = re.match(r"'(\\.[^']*|[^'\\])'", src[i:i + 12])
            if m:
                blank(i, i + m.end())
                i += m.end()
            else:
                i += 1  # a lifetime
        else:
            i += 1
    return "".join(out)


def match_brace(masked, open_pos):
    depth = 0
    for k in range(open_pos, len(masked)):
        ch = masked[k]
        if ch == "{":
            depth += 1
        elif ch == "}":
            depth -= 1
            if depth == 0:
                return k
    raise ValueError("unbalanced braces at %d" % open_pos)


def split_top(text, op):
    parts, depth, last, k = [], 0, 0, 0
    while k < len(text):
        ch = text[k]
        if ch in "([{":
            depth += 1
        elif ch in ")]}":
            depth -= 1
        elif depth == 0 and text.startswith(op, k):
            parts.append(text[last:k])
            last = k + len(op)
            k += len(op)
            continue
        k += 1
    parts.append(text[last:])
    return parts


def simplify(cond):
    """Return T, F, or the simplified condition text (which may still hold a token)."""
    cond = cond.strip()
    for _ in range(4):
        cond = cond.replace("!" + T, F).replace("!" + F, T).replace("(" + T + ")", T).replace("(" + F + ")", F)
    ors = []
    for part in split_top(cond, "||"):
        ands = [a.strip() for a in split_top(part, "&&")]
        if F in ands:
            ors.append(F)
            continue
        ands = [a for a in ands if a != T]
        ors.append(T if not ands else " && ".join(ands))
    if T in ors:
        return T
    ors = [o for o in ors if o != F]
    if not ors:
        return F
    if len(ors) == 1:
        return ors[0]
    return " || ".join(ors)


def dedent(body, by=4):
    lines = body.split("\n")
    return "\n".join(l[by:] if l[:by].strip() == "" else l for l in lines)


def line_start(src, pos):
    return src.rfind("\n", 0, pos) + 1


def resolve_ifs(src):
    while True:
        masked = mask(src)
        hit = None
        for m in re.finditer(r"\bif\b", masked):
            brace = masked.find("{", m.end())
            if brace < 0:
                continue
            # the condition ends at the first `{` at paren depth 0
            depth, k = 0, m.end()
            while k < len(masked):
                ch = masked[k]
                if ch in "([":
                    depth += 1
                elif ch in ")]":
                    depth -= 1
                elif ch == "{" and depth == 0:
                    break
                k += 1
            brace = k
            cond = src[m.end():brace]
            if T in cond or F in cond:
                if "let " in masked[m.end():brace]:
                    continue  # `if let` chains are left to the generic pass
                hit = (m.start(), brace, cond)
                break
        if hit is None:
            return src
        if_pos, brace, cond = hit
        close = match_brace(masked, brace)
        res = simplify(cond)
        before = masked[:if_pos].rstrip()
        is_else_arm = before.endswith("else") and not (before[-5:-4].isalnum() or before[-5:-4] == "_")
        # the rest of the chain
        tail = re.match(r"\s*else\b\s*", masked[close + 1:])
        if res not in (T, F):
            if res == cond.strip():
                # nothing structural to do: make the tokens literals so the loop ends
                src = src[:m_end(if_pos)] + cond.replace(T, "true /*GATE*/").replace(F, "false /*GATE*/") + src[brace:]
            else:
                src = src[:if_pos] + "if " + res + " " + src[brace:]
            continue
        # find the end of the whole chain
        chain_end = close + 1
        arms = [(brace, close)]
        else_body = None
        pos = close + 1
        while True:
            t = re.match(r"\s*else\b\s*", masked[pos:])
            if not t:
                break
            nxt = pos + t.end()
            if masked.startswith("if", nxt) and not (masked[nxt + 2].isalnum() or masked[nxt + 2] == "_"):
                depth, k = 0, nxt + 2
                while k < len(masked):
                    ch = masked[k]
                    if ch in "([":
                        depth += 1
                    elif ch in ")]":
                        depth -= 1
                    elif ch == "{" and depth == 0:
                        break
                    k += 1
                c2 = match_brace(masked, k)
                arms.append((k, c2))
                pos = c2 + 1
                chain_end = pos
            else:
                c2 = match_brace(masked, nxt)
                else_body = (nxt, c2)
                chain_end = c2 + 1
                break
        if res == T:
            src = replace_with_body(src, masked, if_pos, chain_end, brace, close, is_else_arm)
        else:
            if tail:
                nxt = close + 1 + tail.end()
                if len(arms) > 1:
                    # `if F {..} else if c2 {..} ...` -> `if c2 {..} ...`
                    src = src[:if_pos] + src[nxt:]
                else:
                    src = replace_with_body(src, masked, if_pos, chain_end, else_body[0], else_body[1], is_else_arm)
            elif is_else_arm:
                else_pos = masked.rfind("else", 0, if_pos)
                src = src[:else_pos].rstrip() + src[chain_end:]
            else:
                ls = line_start(src, if_pos)
                if src[ls:if_pos].strip() == "":
                    end = chain_end
                    if src[end:end + 1] == ";":
                        end += 1
                    nl = src.find("\n", end)
                    if nl >= 0 and src[end:nl].strip() == "":
                        end = nl + 1
                    src = src[:ls] + src[end:]
                else:
                    src = src[:if_pos] + "()" + src[chain_end:]


def m_end(if_pos):
    return if_pos + 2


def replace_with_body(src, masked, if_pos, chain_end, open_b, close_b, is_else_arm):
    body = src[open_b + 1:close_b]
    if is_else_arm:
        return src[:if_pos] + "{" + body + "}" + src[chain_end:]
    ls = line_start(src, if_pos)
    statement = src[ls:if_pos].strip() == ""
    stripped = body.strip()
    mbody = masked[open_b + 1:close_b].strip()
    is_tail = masked[chain_end:].lstrip().startswith("}")
    if statement and (mbody.endswith(";") or mbody.endswith("}") or stripped == "" or is_tail):
        indent = src[ls:if_pos]
        lines = [l for l in body.strip("\n").split("\n") if l.strip()]
        least = min((len(l) - len(l.lstrip(" ")) for l in lines), default=0)
        inner = dedent(body.strip("\n"), max(0, least - len(indent))).rstrip()
        first = inner.lstrip()
        rest = src[chain_end:]
        return src[:ls] + indent + first + rest
    if not statement and ";" not in mbody and "\n" not in stripped:
        return src[:if_pos] + stripped + src[chain_end:]
    return src[:if_pos] + "{" + body + "}" + src[chain_end:]


ALIAS = re.compile(r"[ \t]*let\s+(\w+)\s*=\s*(" + re.escape(T) + "|" + re.escape(F) + r")\s*;[ \t]*\n")


def propagate_aliases(src):
    """`let bb2020 = <resolved>;` -> drop the let and substitute the name in its block."""
    # `let x = F && <anything>;` is F, `let x = T || <anything>;` is T
    for tok, op in ((F, r"&&"), (T, r"\|\|")):
        pat = re.compile(r"(let\s+\w+\s*=\s*)" + re.escape(tok) + r"\s*" + op + r"[^;{}]*;")
        while True:
            masked = mask(src)
            m = pat.search(masked)
            if not m:
                break
            src = src[:m.start()] + src[m.start(1):m.end(1)] + tok + ";" + src[m.end():]
    while True:
        masked = mask(src)
        m = ALIAS.search(masked)
        if not m:
            return src
        name, tok = m.group(1), m.group(2)
        # the enclosing block ends where the brace depth drops below the let's
        depth, end = 0, len(masked)
        for k in range(m.end(), len(masked)):
            ch = masked[k]
            if ch == "{":
                depth += 1
            elif ch == "}":
                depth -= 1
                if depth < 0:
                    end = k
                    break
        body_m, body = masked[m.end():end], src[m.end():end]
        out, last = [], 0
        for u in re.finditer(r"(?<![\w.])" + re.escape(name) + r"(?!\w)", body_m):
            out.append(body[last:u.start()])
            out.append(tok)
            last = u.end()
        out.append(body[last:])
        src = src[:m.start()] + "".join(out) + src[end:]


def generic(src):
    """Tokens outside `if` conditions: drop neutral operands, else make them literals."""
    for _ in range(4):
        src = src.replace("!" + T, F).replace("!" + F, T)
    src = re.sub(re.escape(T) + r"\s*&&\s*", "", src)
    src = re.sub(r"\s*&&\s*" + re.escape(T), "", src)
    src = re.sub(re.escape(F) + r"\s*\|\|\s*", "", src)
    src = re.sub(r"\s*\|\|\s*" + re.escape(F), "", src)
    left = []
    for n, line in enumerate(src.split("\n"), 1):
        if T in line or F in line:
            left.append(n)
    src = src.replace(T, "true /*GATE*/").replace(F, "false /*GATE*/")
    left = [n for n, line in enumerate(src.split("\n"), 1) if "/*GATE*/" in line]
    return src, left


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("src")
    ap.add_argument("dst")
    ap.add_argument("--is", dest="is_", choices=["Bb2016", "Bb2020", "Bb2025"])
    ap.add_argument("--not", dest="not_", action="append", default=[], choices=["Bb2016", "Bb2020", "Bb2025"])
    a = ap.parse_args()
    if not a.is_ and not a.not_:
        ap.error("give --is or --not")
    src = io.open(a.src, encoding="utf-8", newline="").read()
    crlf = "\r\n" in src
    src = src.replace("\r\n", "\n")
    # Only the code is resolved. In the test module `rules` is usually a loop variable over the
    # editions, not the game's edition: those tests are split by hand.
    # (the test MODULE: a `#[cfg(test)]` helper fn in the middle of the code is still code)
    tm = re.search(r"#\[cfg\(test\)\]\s*\n\s*(?:pub\s+)?mod\s", src)
    tests_at = tm.start() if tm else -1
    tests = "" if tests_at < 0 else src[tests_at:]
    if tests_at >= 0:
        src = src[:tests_at]
    masked = mask(src)
    count = 0
    out, last = [], 0
    for m in CMP.finditer(masked):
        op, ed = m.group(1), m.group(2)
        if a.is_:
            val = (ed == a.is_) == (op == "==")
        elif ed in a.not_:
            val = op == "!="
        else:
            continue
        out.append(src[last:m.start()])
        out.append(T if val else F)
        last = m.end()
        count += 1
    out.append(src[last:])
    src = "".join(out)
    for _ in range(3):
        src = resolve_ifs(propagate_aliases(src))
    src, left = generic(src)
    src += tests
    if crlf:
        src = src.replace("\n", "\r\n")
    io.open(a.dst, "w", encoding="utf-8", newline="").write(src)
    print("%d gates resolved -> %s" % (count, a.dst))
    if left:
        print("literals left on lines: %s" % ", ".join(map(str, left)))
    return 0


if __name__ == "__main__":
    sys.exit(main())
