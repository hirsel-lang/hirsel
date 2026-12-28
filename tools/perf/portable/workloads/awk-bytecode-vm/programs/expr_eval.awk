function eval_factor(    t, v) {
    t = tok[pos]
    if (t == "-") {
        pos++
        return -eval_factor()
    }
    if (t == "(") {
        pos++
        v = eval_expr()
        if (tok[pos] == ")") {
            pos++
        }
        return v
    }
    pos++
    return t + 0
}

function eval_term(    lhs, op, rhs) {
    lhs = eval_factor()
    while (pos <= ntok) {
        op = tok[pos]
        if (op == "*") {
            pos++
            rhs = eval_factor()
            lhs = lhs * rhs
        } else if (op == "/") {
            pos++
            rhs = eval_factor()
            if (rhs == 0) {
                rhs = 1
            }
            lhs = int(lhs / rhs)
        } else if (op == "%") {
            pos++
            rhs = eval_factor()
            if (rhs == 0) {
                rhs = 1
            }
            lhs = lhs % rhs
        } else {
            break
        }
    }
    return lhs
}

function eval_expr(    lhs, op, rhs) {
    lhs = eval_term()
    while (pos <= ntok) {
        op = tok[pos]
        if (op == "+") {
            pos++
            rhs = eval_term()
            lhs = lhs + rhs
        } else if (op == "-") {
            pos++
            rhs = eval_term()
            lhs = lhs - rhs
        } else {
            break
        }
    }
    return lhs
}

BEGIN {
    FS = "\t"
}

{
    ntok = split($3, tok, " ")
    pos = 1
    v = eval_expr()
    w = $2 + 0
    b = v % 32
    if (b < 0) {
        b += 32
    }
    bucket[b]++
    sum_v += v
    sum_wv += v * w
    if (NR <= 20) {
        printf "EVAL %s %.0f\n", $1, v
    }
}

END {
    for (i = 0; i < 32; i++) {
        printf "BUCKET %02d %d\n", i, bucket[i] + 0
    }
    printf "TOTAL %d %.0f %.0f\n", NR, sum_v + 0, sum_wv + 0
}
