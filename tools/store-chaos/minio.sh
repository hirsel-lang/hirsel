#!/bin/bash
set -euo pipefail
script_dir=$(cd -- "$(dirname -- "$0")" && pwd)
pitr_tmp=$(mktemp -d)
mkdir "$pitr_tmp/certs" "$pitr_tmp/certs/CAs"
pitr_name="pitr-chaos-${pitr_tmp##*.}"
cleanup() {
    if docker inspect "$pitr_name" >/dev/null 2>&1; then
        docker rm -f "$pitr_name" >/dev/null
    fi
    rm -rf "$pitr_tmp"
}
trap cleanup EXIT
fixture="$script_dir/../tests/_support/identity.go"
go run "$fixture" cert "$pitr_tmp/ca.crt" "$pitr_tmp/ca.key" hirsel-chaos-ca 1 ca -
go run "$fixture" cert "$pitr_tmp/certs/public.crt" "$pitr_tmp/certs/private.key" localhost 1 \
    "$pitr_tmp/ca.crt" "$pitr_tmp/ca.key" DNS:localhost IP:127.0.0.1
cp "$pitr_tmp/ca.crt" "$pitr_tmp/certs/CAs/ca.crt"
# The unprivileged MinIO container must be able to read its disposable key.
chmod 644 "$pitr_tmp/certs/private.key" "$pitr_tmp/certs/public.crt" "$pitr_tmp/ca.crt" "$pitr_tmp/certs/CAs/ca.crt"
export MINIO_ROOT_USER="pitr-probe"
MINIO_ROOT_PASSWORD=$(od -An -N24 -tx1 /dev/urandom | tr -d " \n")
export MINIO_ROOT_PASSWORD
export AWS_ACCESS_KEY_ID="$MINIO_ROOT_USER" AWS_SECRET_ACCESS_KEY="$MINIO_ROOT_PASSWORD"
pitr_image='bitnamilegacy/minio@sha256:a70e90bb70f4732221901de53502334cef58665c6c4275a014d47adad10e1883'
pitr_entrypoint=/opt/bitnami/minio/bin/minio
docker run --rm --entrypoint "$pitr_entrypoint" "$pitr_image" --version >&2
docker run --detach --name "$pitr_name" -e MINIO_ROOT_USER -e MINIO_ROOT_PASSWORD \
    --entrypoint "$pitr_entrypoint" -p 127.0.0.1::9000 --tmpfs /pitr-data:mode=1777,size=128m \
    -v "$pitr_tmp/certs:/pitr-certs:ro" "$pitr_image" \
    server /pitr-data --certs-dir /pitr-certs --address :9000 >/dev/null
endpoint="https://$(docker port "$pitr_name" 9000/tcp)"
for ((attempt=0; attempt<20; attempt++)); do
    if curl -fsS --cacert "$pitr_tmp/ca.crt" "$endpoint/minio/health/live" 2>/dev/null; then
        python3 "$script_dir/s3.py" --port "${endpoint##*:}" --ca "$pitr_tmp/ca.crt" \
            --cert "$pitr_tmp/certs/public.crt" --key "$pitr_tmp/certs/private.key" "$@"
        exit
    fi
    sleep 1
done
printf '%s\n' 'MinIO health endpoint did not become ready.'
exit 1
