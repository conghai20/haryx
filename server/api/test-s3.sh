#!/usr/bin/env bash
# The object store client against a real SeaweedFS (S3 gateway), in Docker:
#   server/api/test-s3.sh
set -euo pipefail
cd "$(dirname "$0")"
NET=haryx-s3-test
SW=haryx-s3-test-sw
IMAGE=chrislusf/seaweedfs:4.58
CONF="$PWD/.s3-test"
cleanup() { docker rm -f "$SW" >/dev/null 2>&1 || true; docker network rm "$NET" >/dev/null 2>&1 || true; rm -rf "$CONF"; }
trap cleanup EXIT
cleanup
mkdir -p "$CONF"
cat > "$CONF/s3.json" <<'JSON'
{"identities":[{"name":"haryx","credentials":[{"accessKey":"test","secretKey":"testsecret"}],"actions":["Admin","Read","Write","List","Tagging"]}]}
JSON
chmod 644 "$CONF/s3.json"; chmod 755 "$CONF"
docker network create "$NET" >/dev/null
docker run -d --rm --name "$SW" --network "$NET" -v "$CONF/s3.json:/etc/seaweedfs/s3.json:ro" \
    "$IMAGE" server -dir=/data -s3 -s3.port=8333 -s3.config=/etc/seaweedfs/s3.json >/dev/null
for _ in $(seq 1 60); do
    docker run --rm --network "$NET" curlimages/curl:8.11.1 -s -o /dev/null "http://$SW:8333/" && break
    sleep 1
done
docker run --rm --network "$NET" -v "$PWD:/src" -w /src \
    -v haryx-go-mod:/go/pkg/mod -v haryx-go-build:/root/.cache/go-build \
    -e HARYX_S3_TEST_ENDPOINT="http://$SW:8333" golang:1.27 go test -run TestLive -v ./internal/objstore "$@"
