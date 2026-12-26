cinnabar = {
    source = path.getabsolute(path.join(_SCRIPT_DIR, "..")),
}

local machines = { x86 = "i686", x86_64 = "x86_64", ARM64 = "aarch64" }

local function gcc(cfg)
    return cfg.toolset ~= nil and cfg.toolset:startswith("gcc")
end

function cinnabar.target(cfg)
    local machine = machines[cfg.architecture or ""]
    if not machine then
        error("cinnabar: the workspace needs an architecture of x86, x86_64 or ARM64", 0)
    end
    return machine .. (gcc(cfg) and "-pc-windows-gnu" or "-pc-windows-msvc")
end

function cinnabar.library(cfg)
    return gcc(cfg) and "cinnabar_c:static" or "cinnabar_c"
end

function cinnabar.runtime(cfg)
    return gcc(cfg) and "" or " -- -C target-feature=+crt-static"
end

function cinnabar.import()
    dependson { "cinnabar" }
    links { "%{cinnabar.library(cfg)}", "ntdll", "userenv", "ws2_32", "dbghelp", "synchronization" }
    libdirs { path.join(cinnabar.source, "target/%{cinnabar.target(cfg)}/release") }
    cinnabar.includes()
end

function cinnabar.includes()
    includedirs { path.join(cinnabar.source, "capi/include") }
end

function cinnabar.project()
    local where = ' --package cinnabar-c --target %{cinnabar.target(cfg)}'
        .. ' --manifest-path "' .. path.join(cinnabar.source, "Cargo.toml")
        .. '" --target-dir "' .. path.join(cinnabar.source, "target") .. '"'
    local build = 'cargo rustc --lib --release --locked --crate-type staticlib,cdylib' .. where .. '%{cinnabar.runtime(cfg)}'
    project "cinnabar"
        kind "Makefile"
        buildcommands { build }
        rebuildcommands { build }
        cleancommands { 'cargo clean --release' .. where }
end
