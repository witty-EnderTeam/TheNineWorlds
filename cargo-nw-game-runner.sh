#!/usr/bin/env sh
# Custom runner for nw-game: copies the executable to payload/ then runs it.
# Invoked via .cargo/config.toml [target.*] runner

set -eu

# Arguments: $1 = path to the built executable, $2... = args to pass through
if [ $# -lt 1 ]; then
    echo "ERROR: No executable path provided to runner" >&2
    exit 1
fi

EXE_PATH="$1"
shift
EXE_ARGS="$@"

# Determine profile from executable path (contains /debug/ or /release/)
PROFILE="debug"
case "$EXE_PATH" in
    */release/*) PROFILE="release" ;;
esac

# Build payload directory: target/<profile>/payload
PAYLOAD_DIR="target/${PROFILE}/payload"

# Ensure payload directory exists
mkdir -p "${PAYLOAD_DIR}"

# Copy executable to payload
cp "${EXE_PATH}" "${PAYLOAD_DIR}/"
echo "Copied $(basename "${EXE_PATH}") to ${PAYLOAD_DIR}"

# Execute from payload directory
cd "${PAYLOAD_DIR}"
exec "./$(basename "${EXE_PATH}")" ${EXE_ARGS}