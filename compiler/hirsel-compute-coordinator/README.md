# Compute coordinator

The HTTPS service behind `hirsel.ai/compute@1/session`. It takes `LISTEN_ADDRESS TLS_NAME`.
It places each declared attempt on one approved
[Compute worker](../hirsel-compute-worker/README.md) and returns that worker's checked
result. It holds no signer and no Depot token.

A declaration is rebuilt from the coordinator's own `config`, so a different caller, kit,
generation, signer, trust bundle or limit is refused before any worker hears of it. The
bearer decides the role. A worker is used only while it names itself and the approved
generation.

`config` holds the remote client's approved set (`compiler`, `kit`, `generation`, `caller`,
`principal`, `profile`, `isolation`, `roots.pem`, `compute.addr`, `compute.name`,
`build.key`, `test.key`), plus:

* `chain.pem`, the service's certificate chain.
* `workers`, one worker name per line, at most 32, with `NAME.addr` and `NAME.name` for each.
* `release.policy` and `release.audience`, only when release builds are allowed.

`feed` is the controller's `STATE/identity` directory. The coordinator replaces
`totals.json` there every two seconds. `cpu_ms` and the `first_byte`, `transfer`,
`compute`, `verify` and `drain` summaries are not measured and stay zero.

```bash
hirsel build hirsel-compute-coordinator --release \
    --grant Args --grant Stderr --grant Clock --grant Tasks \
    --grant ReadOnlyDir=config --grant Dir=feed \
    --grant "Net=Listen $IP/32 $PORT-$PORT;Connect $WORKER_IP/32 $WPORT-$WPORT;Tls $WORKER $WPORT-$WPORT Roots=sha256:$ROOTS" \
    --grant 'Secret:tls=file:tls.key tls_serve' \
    --grant 'Secret:builder=file:builder mac' --grant 'Secret:tester=file:tester mac' \
    --grant "Secret:link=file:link tls_send($WORKER)" -o compute-coordinator
```

Attempts live in memory. After a restart a `Status` for an earlier attempt answers
`Undecided`, and the client reports it as unavailable without retrying.
