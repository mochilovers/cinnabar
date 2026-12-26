cmake_minimum_required(VERSION 3.21)
project(example LANGUAGES C CXX)

set(CINNABAR_FROM "" CACHE STRING "a git repository to fetch cinnabar from, the checkout this is in where empty")
set(CINNABAR_TAG "main" CACHE STRING "what to fetch of it")

if(CINNABAR_FROM)
    include(FetchContent)
    FetchContent_Declare(cinnabar GIT_REPOSITORY "${CINNABAR_FROM}" GIT_TAG "${CINNABAR_TAG}")
    FetchContent_MakeAvailable(cinnabar)
else()
    add_subdirectory(../../.. cinnabar)
endif()

add_library(example SHARED ../mod.cpp)
target_link_libraries(example PRIVATE cinnabar::cinnabar)

add_executable(host ../host.cpp)
target_link_libraries(host PRIVATE example)
if(WIN32 AND CINNABAR_SHARED)
    add_custom_command(TARGET example POST_BUILD
        COMMAND ${CMAKE_COMMAND} -E copy_if_different $<TARGET_RUNTIME_DLLS:example> $<TARGET_FILE_DIR:example>
        COMMAND_EXPAND_LISTS)
endif()
