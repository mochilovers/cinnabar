include "../../cinnabar.lua"

workspace "example"
    location "build"
    configurations { "Debug", "Release" }
    platforms { "x64", "Win32" }
    language "C++"
    cppdialect "C++20"
    warnings "Extra"
    staticruntime "On"
    symbols "On"
    targetdir "build/bin/%{cfg.platform}/%{cfg.buildcfg}"

    filter "platforms:x64"
        architecture "x86_64"
    filter "platforms:Win32"
        architecture "x86"
    filter "configurations:Debug"
        runtime "Debug"
    filter "configurations:Release"
        runtime "Release"
        optimize "Speed"
        linktimeoptimization "On"
    filter {}

project "example"
    kind "SharedLib"
    files { "../mod.cpp" }
    cinnabar.import()

project "host"
    kind "ConsoleApp"
    files { "../host.cpp" }
    links { "example" }

cinnabar.project()
