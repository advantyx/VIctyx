#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd -P)"
SCRIPT_PATH="$SCRIPT_DIR/$(basename "${BASH_SOURCE[0]}")"
# shellcheck source=/dev/null
source "$SCRIPT_DIR/common.sh"

REPO_ROOT="$(victyx_repo_root)"
victyx_load_config "$REPO_ROOT"

DRY_RUN=0
RUN_SETUP=0
NO_TAIL=0
PRINT_ENV=0
ZIP_LOGS=0
PROFILE="release"
GAME_ARG=""
PASS_ARGS=()

usage() {
  cat <<'EOF'
Usage: linux/run.sh [options] [game_exe_or_dir] [-- extra victyx args...]

Launch an Xbox Series title via victyx-engine.exe inside Proton (umu-run).

Options:
  --dry-run                Prepare without passing --execute to victyx-engine.exe
  --zip-logs               Collect logs from the configured Linux run without starting a game
  --setup                  Run linux/setup.sh before launching
  --profile <name>         Binary profile: release (default), diag, or tracy
  --gpu <auto|nvidia|amd>  Override GPU vendor detection
  --no-tail                Do not stream play.log to stdout while running
  --print-env              Print resolved environment and command, then exit
  -h, --help               Show this help message
EOF
}

ORIG_ARGS=("$@")
while [[ $# -gt 0 ]]; do
  case "$1" in
    --zip-logs)
      ZIP_LOGS=1
      shift
      ;;
    --dry-run)
      DRY_RUN=1
      shift
      ;;
    --setup)
      RUN_SETUP=1
      shift
      ;;
    --profile)
      if [[ $# -lt 2 ]]; then
        printf 'error: --profile requires an argument.\n' >&2
        exit 1
      fi
      PROFILE="$2"
      shift 2
      ;;
    --gpu)
      if [[ $# -lt 2 ]]; then
        printf 'error: --gpu requires auto, nvidia, or amd.\n' >&2
        exit 1
      fi
      export VICTYX_LINUX_GPU="$2"
      shift 2
      ;;
    --no-tail)
      NO_TAIL=1
      shift
      ;;
    --print-env)
      PRINT_ENV=1
      shift
      ;;
    -h|--help)
      usage
      exit 0
      ;;
    --)
      shift
      PASS_ARGS+=("$@")
      break
      ;;
    -*)
      PASS_ARGS+=("$1")
      shift
      ;;
    *)
      if [[ -z "$GAME_ARG" ]]; then
        GAME_ARG="$1"
      else
        PASS_ARGS+=("$1")
      fi
      shift
      ;;
  esac
done

case "$PROFILE" in
  release|diag|tracy) ;;
  *)
    printf 'error: invalid profile "%s" (expected release, diag, or tracy).\n' "$PROFILE" >&2
    exit 1
    ;;
esac

if [[ "$ZIP_LOGS" -eq 1 && ( "$RUN_SETUP" -ne 0 || "$DRY_RUN" -ne 0 || "$PRINT_ENV" -ne 0 ) ]]; then
  printf 'error: use --zip-logs separately from --setup, --dry-run or --print-env.\n' >&2
  exit 1
fi

if [[ "$RUN_SETUP" -eq 1 && "$PRINT_ENV" -eq 0 ]]; then
  "$SCRIPT_DIR/setup.sh"
fi

if [[ "$PRINT_ENV" -eq 0 ]] && ! command -v umu-run >/dev/null 2>&1; then
  victyx_reexec_in_nix "$REPO_ROOT" "$SCRIPT_PATH" "${ORIG_ARGS[@]}" || true
  printf 'error: umu-run is required to launch VIctyx under Proton.\n' >&2
  if [[ -f "$REPO_ROOT/flake.nix" ]]; then
    printf 'Install umu-launcher or run: nix develop "%s"\n' "$REPO_ROOT" >&2
  else
    printf 'Install umu-launcher.\n' >&2
  fi
  exit 1
fi

VICTYX_EXE="$REPO_ROOT/target/x86_64-pc-windows-msvc/$PROFILE/victyx-engine.exe"
if [[ ! -f "$VICTYX_EXE" && -f "$REPO_ROOT/bin/victyx-engine.exe" ]]; then
  # Release package layout: prebuilt binary beside the linux/ folder.
  VICTYX_EXE="$REPO_ROOT/bin/victyx-engine.exe"
fi
if [[ ! -f "$VICTYX_EXE" ]]; then
  printf 'error: victyx-engine.exe not found at %s\n' "$VICTYX_EXE" >&2
  printf 'Build it first with: %s/build.sh%s.\n' "$SCRIPT_DIR" "$([[ "$PROFILE" == "release" ]] || printf ' --%s' "$PROFILE")" >&2
  exit 1
fi

PROTON_DIR="$(victyx_find_proton || true)"
if [[ -z "$PROTON_DIR" ]]; then
  printf 'error: no Steam Proton installation found. Set PROTONPATH=/path/to/proton.\n' >&2
  exit 1
fi

export GAMEID="${GAMEID:-umu-default}"
export PROTONPATH="$PROTON_DIR"
export VICTYX_CACHE_DIR="${VICTYX_CACHE_DIR:-$(victyx_to_wine_path "$VICTYX_LINUX_CACHE")}"
export VICTYX_DATA_DIR="${VICTYX_DATA_DIR:-$(victyx_to_wine_path "$VICTYX_LINUX_DATA/data")}"

if [[ "$ZIP_LOGS" -eq 1 ]]; then
  log_args=()
  log_mount=()
  if [[ -f "$VICTYX_LINUX_LOG" ]]; then
    log_args=(--play-log "$(victyx_to_wine_path "$VICTYX_LINUX_LOG")")
    log_mount=("$VICTYX_LINUX_LOG")
  else
    printf 'warning: play log missing at %s; collecting remaining diagnostics.\n' "$VICTYX_LINUX_LOG" >&2
  fi
  data_mount="$(victyx_wine_dir_on_host "$VICTYX_DATA_DIR" "$WINEPREFIX")"
  # As in a normal launch, expose the cache so a pipeline directory named
  # in settings.ini can be reached. The CLI selects its diagnostic text files.
  cache_mount="$(victyx_wine_dir_on_host "$VICTYX_CACHE_DIR" "$WINEPREFIX")"
  pipeline_mount="$(victyx_wine_dir_on_host "${VICTYX_PIPELINE_CACHE_DIR:-}" "$WINEPREFIX")"
  PV_RW="$(victyx_collect_pv_paths "$REPO_ROOT" "$VICTYX_LINUX_DATA" "$VICTYX_LINUX_CACHE" "$WINEPREFIX" "$data_mount" "$cache_mount" "$pipeline_mount" "${log_mount[@]}")"
  if [[ -n "$PV_RW" ]]; then
    export PRESSURE_VESSEL_FILESYSTEMS_RW="$PV_RW"
  fi
  exec umu-run "$VICTYX_EXE" zip-logs "${log_args[@]}"
fi

GAME_INPUT="${GAME_ARG:-${VICTYX_GAME_EXE:-}}"
if [[ -z "$GAME_INPUT" ]]; then
  printf 'error: no game executable specified.\n' >&2
  printf 'Pass /path/to/game_scarlett_master.exe or set VICTYX_GAME_EXE in ~/.config/victyx/linux.env.\n' >&2
  exit 1
fi

if [[ -d "$GAME_INPUT" ]]; then
  if [[ -f "$GAME_INPUT/game_scarlett_master.exe" ]]; then
    GAME_EXE="$GAME_INPUT/game_scarlett_master.exe"
  elif [[ -f "$GAME_INPUT/game/game_scarlett_master.exe" ]]; then
    GAME_EXE="$GAME_INPUT/game/game_scarlett_master.exe"
  else
    printf 'error: could not find game_scarlett_master.exe inside directory "%s".\n' "$GAME_INPUT" >&2
    exit 1
  fi
else
  GAME_EXE="$GAME_INPUT"
fi

if [[ ! -f "$GAME_EXE" ]]; then
  printf 'error: game executable not found: %s\n' "$GAME_EXE" >&2
  exit 1
fi
GAME_EXE="$(victyx_abspath "$GAME_EXE")"
GAME_DIR="$(dirname "$GAME_EXE")"

if [[ ! -f "$WINEPREFIX/pfx/system.reg" ]]; then
  printf 'warning: Proton prefix %s is not initialized yet; run %s/setup.sh first for best results.\n' "$WINEPREFIX" "$SCRIPT_DIR" >&2
elif victyx_has_old_d3dcompiler; then
  printf 'warning: d3dcompiler_47.dll is an outdated 2013 version; run %s/setup.sh to update it for host ray tracing.\n' "$SCRIPT_DIR" >&2
elif ! victyx_has_native_d3dcompiler; then
  printf 'info: native d3dcompiler_47.dll is not installed in %s/pfx; using Wine builtin compiler for RT helper shaders. Host ray tracing still requires a D3D12 tier 1.1 device; run %s/setup.sh only if builtin shader compilation fails.\n' "$WINEPREFIX" "$SCRIPT_DIR" >&2
fi

if [[ -n "${VICTYX_RESOLUTION:-}" ]]; then
  printf 'warning: VICTYX_RESOLUTION=%s is set; Xbox Series X builds allocate a fixed 64 MiB 4K backbuffer arena and can assert on lower resolutions.\n' "$VICTYX_RESOLUTION" >&2
fi

GPU_VENDOR="$(victyx_detect_gpu)"
CPUS="$(nproc 2>/dev/null || echo 8)"
PRELOAD_DEFAULT="$(( (CPUS * 3) / 4 ))"
[[ "$PRELOAD_DEFAULT" -lt 4 ]] && PRELOAD_DEFAULT=4
[[ "$PRELOAD_DEFAULT" -gt 18 ]] && PRELOAD_DEFAULT=18

DSTORAGE_DEFAULT="$(( (CPUS * 2) / 3 ))"
[[ "$DSTORAGE_DEFAULT" -lt 4 ]] && DSTORAGE_DEFAULT=4
[[ "$DSTORAGE_DEFAULT" -gt 16 ]] && DSTORAGE_DEFAULT=16

# When VICTYX_PIPELINE_BLOBS=0 (#732 RADV/RDNA2 workaround), avoid forcing
# vkd3d-proton's pipeline_library_app_cache unless the user set VKD3D_CONFIG.
_blobs_lower="${VICTYX_PIPELINE_BLOBS:-1}"
_blobs_lower="${_blobs_lower,,}"
if [[ "$_blobs_lower" != "0" && "$_blobs_lower" != "off" ]]; then
  export VKD3D_CONFIG="${VKD3D_CONFIG:-pipeline_library_app_cache}"
fi

SHADER_REPLACE_DIR="$REPO_ROOT/target/shader-replace"
if [[ ! -d "$SHADER_REPLACE_DIR" && -d "$REPO_ROOT/bin/shader-replace" ]]; then
  # Release package layout.
  SHADER_REPLACE_DIR="$REPO_ROOT/bin/shader-replace"
fi
if [[ -d "$SHADER_REPLACE_DIR" && -z "${VICTYX_SHADER_REPLACE:-}" ]]; then
  export VICTYX_SHADER_REPLACE
  VICTYX_SHADER_REPLACE="$(victyx_to_wine_path "$SHADER_REPLACE_DIR")"
fi

export VICTYX_FRAME_RATE="${VICTYX_FRAME_RATE:-60}"
# Leave VICTYX_PRELOAD_THREADS unset unless the user chose one so VIctyx's
# RAM- and UMA-aware worker cap protects 16 GB systems and handhelds (#456, #755).
export VICTYX_DSTORAGE_WORKERS="${VICTYX_DSTORAGE_WORKERS:-$DSTORAGE_DEFAULT}"
export VICTYX_DSTORAGE_STAGING_MB="${VICTYX_DSTORAGE_STAGING_MB:-128}"
export VICTYX_DSTORAGE_CACHE_GB="${VICTYX_DSTORAGE_CACHE_GB:-64}"

# Discover libraries without pinning the upscaler or its mode over settings.ini/F10.
dlss_symlinks=()
fsr_symlinks=()
case "$GPU_VENDOR" in
  nvidia)
    export PROTON_FORCE_NVAPI="${PROTON_FORCE_NVAPI:-1}"
    export VKD3D_FILTER_DEVICE_NAME="${VKD3D_FILTER_DEVICE_NAME:-NVIDIA}"
    export DXVK_FILTER_DEVICE_NAME="${DXVK_FILTER_DEVICE_NAME:-NVIDIA}"
    export __GL_SHADER_DISK_CACHE="${__GL_SHADER_DISK_CACHE:-1}"
    export __GL_SHADER_DISK_CACHE_SKIP_CLEANUP="${__GL_SHADER_DISK_CACHE_SKIP_CLEANUP:-1}"
    export __GL_SHADER_DISK_CACHE_PATH="${__GL_SHADER_DISK_CACHE_PATH:-$VICTYX_LINUX_CACHE/gl-shader-cache}"

    if [[ -e "$VICTYX_LINUX_DLSS_DIR/nvngx_dlss.dll" ]]; then
      export VICTYX_DLSS_PATH="${VICTYX_DLSS_PATH:-$(victyx_to_wine_path "$VICTYX_LINUX_DLSS_DIR")}"
      export VICTYX_REFLEX="${VICTYX_REFLEX:-boost}"
      dlss_symlinks+=("$VICTYX_LINUX_DLSS_DIR/nvngx_dlss.dll")
      if [[ -e "$VICTYX_LINUX_DLSS_DIR/nvngx_dlssg.dll" ]]; then
        export VICTYX_FRAME_GENERATION="${VICTYX_FRAME_GENERATION:-2x}"
        # The generator is left unnamed on purpose: one named here is never
        # replaced when it fails, and DLSS's cannot generate on RTX 20/30 (it
        # needs an RTX 40 or newer card; NGX answers 0xBAD00001
        # FeatureNotSupported), so naming it leaves frame generation off for
        # the whole run. Unnamed, the layer takes DLSS's where it can generate
        # and FSR's where it cannot. Name one here
        # (VICTYX_FRAME_GENERATOR=dlss|fsr|mvfg|ditto) to pin it.
        dlss_symlinks+=("$VICTYX_LINUX_DLSS_DIR/nvngx_dlssg.dll")
      fi
      if [[ -e "$VICTYX_LINUX_DLSS_DIR/nvngx_dlssd.dll" ]]; then
        dlss_symlinks+=("$VICTYX_LINUX_DLSS_DIR/nvngx_dlssd.dll")
      fi
    fi
    ;;
  amd)
    export AMD_VULKAN_ICD="${AMD_VULKAN_ICD:-RADV}"
    # The glass prepass is left out for AMD's Windows compiler (amdxc64), which
    # RADV is not: keep it.
    export VICTYX_AMD_GLASS_PREPASS="${VICTYX_AMD_GLASS_PREPASS:-1}"
    # FSR 4 in place of FSR 3.1, when this Proton can (victyx_proton_has_fsr4).
    if victyx_proton_has_fsr4 "$PROTON_DIR"; then
      export PROTON_FSR4_UPGRADE="${PROTON_FSR4_UPGRADE:-1}"
    fi
    if [[ -z "${VICTYX_FSR_PATH:-}" && -f "$VICTYX_LINUX_FSR_DIR/amd_fidelityfx_loader_dx12.dll" ]]; then
      VICTYX_FSR_PATH="$(victyx_to_wine_path "$VICTYX_LINUX_FSR_DIR")"
      export VICTYX_FSR_PATH
    elif [[ -z "${VICTYX_FSR_PATH:-}" && -f "$REPO_ROOT/bin/fsr/amd_fidelityfx_loader_dx12.dll" ]]; then
      # Release package: the DLLs it ships.
      VICTYX_FSR_PATH="$(victyx_to_wine_path "$REPO_ROOT/bin/fsr")"
      export VICTYX_FSR_PATH
    fi
    for fsr_dll in amd_fidelityfx_loader_dx12.dll amd_fidelityfx_upscaler_dx12.dll amd_fidelityfx_framegeneration_dx12.dll; do
      if [[ -e "$VICTYX_LINUX_FSR_DIR/$fsr_dll" ]]; then
        fsr_symlinks+=("$VICTYX_LINUX_FSR_DIR/$fsr_dll")
      fi
    done
    if [[ "${VICTYX_RADV_TRANSFER_QUEUE:-0}" == "1" ]]; then
      case ",${RADV_EXPERIMENTAL:-}," in
        *,transfer_queue,*) ;;
        ,,) export RADV_EXPERIMENTAL="transfer_queue" ;;
        *) export RADV_EXPERIMENTAL="${RADV_EXPERIMENTAL},transfer_queue" ;;
      esac
    fi
    ;;
esac

PV_RW="$(victyx_collect_pv_paths \
  "$REPO_ROOT" \
  "$GAME_DIR" \
  "$VICTYX_LINUX_DATA" \
  "$VICTYX_LINUX_CACHE" \
  "$WINEPREFIX" \
  "$VICTYX_LINUX_DLSS_DIR" \
  "$VICTYX_LINUX_FSR_DIR" \
  "${dlss_symlinks[@]}" \
  "${fsr_symlinks[@]}")"
if [[ -n "$PV_RW" ]]; then
  export PRESSURE_VESSEL_FILESYSTEMS_RW="$PV_RW"
fi

VICTYX_EXE_WIN="$(victyx_to_wine_path "$VICTYX_EXE")"
GAME_EXE_WIN="$(victyx_to_wine_path "$GAME_EXE")"
LOG_WIN="$(victyx_to_wine_path "$VICTYX_LINUX_LOG")"

RUN_ARGS=("run" "$GAME_EXE_WIN")
if [[ "$DRY_RUN" -eq 0 ]]; then
  RUN_ARGS+=("--execute")
fi
RUN_ARGS+=("${PASS_ARGS[@]}")

if [[ "$PRINT_ENV" -eq 1 ]]; then
  cat <<EOF
GPU vendor:                   $GPU_VENDOR
PROTONPATH:                   $PROTONPATH
WINEPREFIX:                   $WINEPREFIX
VICTYX_LINUX_DATA:              $VICTYX_LINUX_DATA
VICTYX_LINUX_CACHE:             $VICTYX_LINUX_CACHE
PRESSURE_VESSEL_FILESYSTEMS_RW=${PRESSURE_VESSEL_FILESYSTEMS_RW:-}
VICTYX_CACHE_DIR:               $VICTYX_CACHE_DIR
VICTYX_DATA_DIR:                $VICTYX_DATA_DIR
VICTYX_SHADER_REPLACE:          ${VICTYX_SHADER_REPLACE:-}
VICTYX_DLSS_PATH:               ${VICTYX_DLSS_PATH:-}
VICTYX_UPSCALER:                ${VICTYX_UPSCALER:-}
VICTYX_UPSCALER_SCALE:          ${VICTYX_UPSCALER_SCALE:-}
VICTYX_FRAME_GENERATION:        ${VICTYX_FRAME_GENERATION:-}
VICTYX_FRAME_GENERATOR:         ${VICTYX_FRAME_GENERATOR:-}
VICTYX_REFLEX:                  ${VICTYX_REFLEX:-}
VICTYX_DISPLAY_MODE:            ${VICTYX_DISPLAY_MODE:-}
VICTYX_PRELOAD_THREADS:         ${VICTYX_PRELOAD_THREADS:-}
VICTYX_DSTORAGE_WORKERS:        ${VICTYX_DSTORAGE_WORKERS:-}
VICTYX_EXE_WIN:                 $VICTYX_EXE_WIN
GAME_EXE_WIN:                 $GAME_EXE_WIN
LOG_WIN:                      $LOG_WIN
EOF
  exit 0
fi

mkdir -p "$(dirname "$VICTYX_LINUX_LOG")" "$VICTYX_LINUX_DATA/data" "$VICTYX_LINUX_CACHE/gl-shader-cache"
: > "$VICTYX_LINUX_LOG"

BATCH_ARGS=()
for arg in "${RUN_ARGS[@]}"; do
  # Quote any argument that contains spaces for cmd.exe.
  if [[ "$arg" == *[[:space:]]* ]]; then
    BATCH_ARGS+=("\"$arg\"")
  else
    BATCH_ARGS+=("$arg")
  fi
done

BATCH_FILE="$(mktemp -p "$VICTYX_LINUX_CACHE" victyx-launch.XXXXXX.cmd)"
BATCH_WIN="$(victyx_to_wine_path "$BATCH_FILE")"

cat > "$BATCH_FILE" <<EOF
@echo off
"$VICTYX_EXE_WIN" ${BATCH_ARGS[*]} > "$LOG_WIN" 2>&1
set VICTYX_RC=%ERRORLEVEL%
echo [victyx exited with code %VICTYX_RC%] >> "$LOG_WIN"
exit /b %VICTYX_RC%
EOF

TAIL_PID=""
cleanup() {
  victyx_inhibit_idle_stop
  if [[ -n "$TAIL_PID" ]]; then
    kill "$TAIL_PID" 2>/dev/null || true
    wait "$TAIL_PID" 2>/dev/null || true
  fi
  rm -f "$BATCH_FILE"
}
trap cleanup EXIT

if [[ "$NO_TAIL" -eq 0 ]]; then
  tail -n +1 -f "$VICTYX_LINUX_LOG" &
  TAIL_PID=$!
fi

if [[ "$DRY_RUN" -eq 0 ]]; then
  victyx_inhibit_idle_start || true
fi

# AMD's FidelityFX frame generation reads the Windows build and does not start on a Windows 10
# build, which is what a Proton prefix reports ("the context could not be made (FidelityFX 6)").
# Report Windows 11 to victyx-engine.exe only (Wine's per-program setting), once per prefix.
# VICTYX_WIN11=0 leaves the prefix as it is.
if [[ "$DRY_RUN" -eq 0 && "$GPU_VENDOR" == "amd" && -n "${VICTYX_FSR_PATH:-}" && "${VICTYX_WIN11:-1}" != "0" ]]     && ! victyx_has_win11_appdefault "$WINEPREFIX/pfx/user.reg"; then
  printf 'Reporting Windows 11 to victyx-engine.exe for FSR frame generation (VICTYX_WIN11=0 skips this)...
'
  if ! umu-run reg add 'HKCU\Software\Wine\AppDefaults\victyx-engine.exe' /v Version /t REG_SZ /d win11 /f >/dev/null 2>&1; then
    printf 'warning: could not set Windows 11 for victyx-engine.exe: FSR frame generation may not start.
' >&2
  fi
fi

set +e
umu-run cmd /c "$BATCH_WIN"
UMU_RC=$?
set -e

sleep 0.2
VICTYX_RC="$(sed -n 's/^\[victyx exited with code \([0-9-]*\)\].*/\1/p' "$VICTYX_LINUX_LOG" | tail -n 1 | tr -d '\r')"

# A run that ended before its first frame (#4000): say what is known and which
# Proton to try, whatever the exit status was.
victyx_no_first_frame_hint "$VICTYX_LINUX_LOG" "$PROTON_DIR"
# A run the driver's shader compiler ended, under a Proton known for it.
victyx_old_translator_hint "$VICTYX_LINUX_LOG" "$PROTON_DIR"

if [[ "$UMU_RC" -ne 0 ]]; then
  exit "$UMU_RC"
fi
if [[ -n "$VICTYX_RC" && "$VICTYX_RC" -ne 0 ]]; then
  exit "$VICTYX_RC"
fi
