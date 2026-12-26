# Hirsel QUIC + HTTP/3 endpoints for the QUIC Interop Runner (qns).
# tools/qns/gate (image / h3-image modes) stages this file next to:
#   - endpoint-h3: live runner.serve_edge_h3 serving the `http3` case
#   - endpoint-hq: HTTP/3 client and QUIC HTTP/0.9 (`hq-interop`) endpoint
FROM martenseemann/quic-network-simulator-endpoint@sha256:78d81987a522d543e0781f89c46954a6427588f891b52456f744391ac2b9909b AS http3
RUN apt-get update && apt-get install -y --no-install-recommends gnutls-bin && rm -rf /var/lib/apt/lists/*
COPY endpoint-h3 /endpoint-h3
# The qns entrypoint. Per the qns specification, an unsupported test case or
# role exits 127.
COPY --chmod=755 <<'EOF' /run_endpoint
#!/bin/bash
set -e
/setup.sh
case "${ROLE:-server}:${TESTCASE:-}" in
  client:http3) [ -x /endpoint-hq ] || exit 127 ;;
  server:handshake|server:transfer|server:multiplexing|server:retry|server:resumption|server:zerortt|server:http3) ;;
  *) exit 127 ;;
esac
mkdir -p /hq /logs
# Convert the runner's PEM chain (leaf first) and private key into DER for Hirsel.
awk '/BEGIN CERTIFICATE/ { n++ } { print > ("/hq/c" n ".pem") }' /certs/cert.pem
count=$(ls /hq/c*.pem | wc -l)
for i in $(seq 1 "$count"); do
  certtool --certificate-info --infile "/hq/c$i.pem" --outder --outfile "/hq/cert-$((i - 1)).der"
done
if [ "${ROLE:-server}" = client ]; then
  /wait-for-it.sh sim:57832 -s -t 30
  pin=$(sha256sum /hq/cert-0.der | cut -d' ' -f1)
  read -r -a urls <<< "$REQUESTS"
  /endpoint-hq client http3 "$pin" "${CLIENT_PARAMS:-normal}" "${urls[@]}" > /logs/client.log 2>&1 || exit 1
  # Hirsel writes 0600. The runner compares downloads as the host user.
  chmod a+r /downloads/*
  exit 0
fi
certtool --to-p8 --no-text --password= --load-privkey /certs/priv.key --outder --outfile /hq/key.der
# The fleet KEK the Edge wraps its leaf and ticket keys under (endpoint-h3's
# Secret grant), outside the granted /hq directory.
mkdir -p /kek
head -c 32 /dev/urandom > /kek/kek.bin
status=0
if [ "$TESTCASE" = http3 ]; then
  role=server
  # The external GOAWAY cell: drain with GOAWAY once the first request is accepted.
  if [ "${SERVER_PARAMS:-}" = goaway ]; then
    role=server-goaway
  fi
  /endpoint-h3 "$role" "$count" > /logs/server.log 2>&1 || status=$?
else
  /endpoint-hq server "$TESTCASE" "$count" > /logs/server.log 2>&1 || status=$?
fi
[ "$status" = 0 ] || exit 1
EOF
RUN chmod +x /endpoint-h3 && mkdir -p /hq && chmod 1777 /hq
ENTRYPOINT ["/run_endpoint"]

FROM http3 AS full
COPY endpoint-hq /endpoint-hq
RUN chmod +x /endpoint-hq
