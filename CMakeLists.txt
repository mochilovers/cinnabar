cmake_minimum_required(VERSION 3.21)

file(READ "${CMAKE_CURRENT_LIST_DIR}/Cargo.toml" cinnabar_manifest)
string(REGEX MATCH "version = \"([0-9.]+)\"" cinnabar_manifest "${cinnabar_manifest}")
set(cinnabar_for_cxx "${CMAKE_CXX_COMPILE_FEATURES}")
project(cinnabar VERSION ${CMAKE_MATCH_1} LANGUAGES C CXX)

option(CINNABAR_SHARED "link cinnabar_c.dll in place of the static library" OFF)
option(CINNABAR_TESTS "build the c and c++ tests" OFF)
set(CINNABAR_TARGET "" CACHE STRING "the rust target to build for, by the compiler where empty")
set(CINNABAR_CARGO_DIR "${CMAKE_CURRENT_BINARY_DIR}/cargo" CACHE PATH "where cargo builds, for builds that share one")

find_program(CINNABAR_CARGO cargo HINTS "$ENV{CARGO_HOME}/bin" "$ENV{USERPROFILE}/.cargo/bin" "$ENV{HOME}/.cargo/bin")
if(NOT CINNABAR_CARGO)
    message(FATAL_ERROR "cinnabar is built by cargo, which is not here: https://rustup.rs")
endif()

function(cinnabar_pick_target out)
    if(CINNABAR_TARGET)
        set(${out} "${CINNABAR_TARGET}" PARENT_SCOPE)
        return()
    endif()
    set(arch "${CMAKE_CXX_COMPILER_ARCHITECTURE_ID}")
    if(NOT arch)
        set(arch "${CMAKE_SYSTEM_PROCESSOR}")
    endif()
    string(TOLOWER "${arch}" arch)
    if(arch MATCHES "arm64|aarch64")
        set(arch "aarch64")
    elseif(CMAKE_SIZEOF_VOID_P EQUAL 4)
        set(arch "i686")
    else()
        set(arch "x86_64")
    endif()
    if(WIN32 AND MINGW)
        set(${out} "${arch}-pc-windows-gnu" PARENT_SCOPE)
    elseif(WIN32)
        set(${out} "${arch}-pc-windows-msvc" PARENT_SCOPE)
    elseif(APPLE)
        set(${out} "${arch}-apple-darwin" PARENT_SCOPE)
    else()
        set(${out} "${arch}-unknown-linux-gnu" PARENT_SCOPE)
    endif()
endfunction()

cinnabar_pick_target(cinnabar_target)

get_filename_component(cinnabar_tools "${CINNABAR_CARGO}" DIRECTORY)
find_program(CINNABAR_RUSTC rustc HINTS "${cinnabar_tools}")
execute_process(
    COMMAND "${CINNABAR_RUSTC}" --print target-libdir --target ${cinnabar_target}
    WORKING_DIRECTORY "${CMAKE_CURRENT_SOURCE_DIR}"
    OUTPUT_VARIABLE cinnabar_std
    OUTPUT_STRIP_TRAILING_WHITESPACE
    ERROR_QUIET)
if(NOT EXISTS "${cinnabar_std}")
    message(FATAL_ERROR "rust has no ${cinnabar_target} here: rustup target add ${cinnabar_target}")
endif()

set(cinnabar_out "${CINNABAR_CARGO_DIR}/${cinnabar_target}/release")
if(WIN32 AND NOT MINGW)
    set(cinnabar_static "${cinnabar_out}/cinnabar_c.lib")
    set(cinnabar_shared "${cinnabar_out}/cinnabar_c.dll")
    set(cinnabar_import "${cinnabar_out}/cinnabar_c.dll.lib")
elseif(WIN32)
    set(cinnabar_static "${cinnabar_out}/libcinnabar_c.a")
    set(cinnabar_shared "${cinnabar_out}/cinnabar_c.dll")
    set(cinnabar_import "${cinnabar_out}/libcinnabar_c.dll.a")
else()
    set(cinnabar_static "${cinnabar_out}/libcinnabar_c.a")
    set(cinnabar_shared "${cinnabar_out}/libcinnabar_c${CMAKE_SHARED_LIBRARY_SUFFIX}")
    set(cinnabar_import "")
endif()

set(cinnabar_runtime "")
if(cinnabar_target MATCHES "msvc")
    set(cinnabar_runtime -- -C target-feature=+crt-static)
endif()

add_custom_target(cinnabar_cargo
    COMMAND "${CINNABAR_CARGO}" rustc --lib --release --locked --package cinnabar-c
        --crate-type staticlib,cdylib --target ${cinnabar_target} --target-dir "${CINNABAR_CARGO_DIR}" ${cinnabar_runtime}
    WORKING_DIRECTORY "${CMAKE_CURRENT_SOURCE_DIR}"
    BYPRODUCTS "${cinnabar_static}" "${cinnabar_shared}" ${cinnabar_import}
    COMMENT "cargo: cinnabar for ${cinnabar_target}"
    USES_TERMINAL
    VERBATIM)

add_library(cinnabar_static STATIC IMPORTED GLOBAL)
add_library(cinnabar_shared SHARED IMPORTED GLOBAL)
set_target_properties(cinnabar_static PROPERTIES IMPORTED_LOCATION "${cinnabar_static}")
set_target_properties(cinnabar_shared PROPERTIES IMPORTED_LOCATION "${cinnabar_shared}")
if(cinnabar_import)
    set_target_properties(cinnabar_shared PROPERTIES IMPORTED_IMPLIB "${cinnabar_import}")
endif()
foreach(cinnabar_kind cinnabar_static cinnabar_shared)
    target_include_directories(${cinnabar_kind} INTERFACE "${CMAKE_CURRENT_SOURCE_DIR}/capi/include")
    if(cinnabar_for_cxx OR PROJECT_IS_TOP_LEVEL)
        target_compile_features(${cinnabar_kind} INTERFACE cxx_std_17)
    endif()
    add_dependencies(${cinnabar_kind} cinnabar_cargo)
endforeach()
if(WIN32)
    target_link_libraries(cinnabar_static INTERFACE kernel32 ntdll userenv ws2_32 dbghelp synchronization)
elseif(NOT APPLE)
    target_link_libraries(cinnabar_static INTERFACE pthread dl m)
endif()

add_library(cinnabar::static ALIAS cinnabar_static)
add_library(cinnabar::shared ALIAS cinnabar_shared)
if(CINNABAR_SHARED)
    add_library(cinnabar::cinnabar ALIAS cinnabar_shared)
else()
    add_library(cinnabar::cinnabar ALIAS cinnabar_static)
endif()

if(CINNABAR_TESTS)
    enable_testing()
    add_subdirectory(capi/tests)
endif()
