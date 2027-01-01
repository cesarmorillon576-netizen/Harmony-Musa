cmake_minimum_required(VERSION 3.21)
set(CMAKE_OSX_DEPLOYMENT_TARGET 11.0 CACHE STRING "")
set(CMAKE_OSX_ARCHITECTURES "x86_64;arm64" CACHE STRING "")
set(CMAKE_CXX_STANDARD 17)
set(CMAKE_LIBRARY_OUTPUT_DIRECTORY "${CMAKE_BINARY_DIR}/salida")
project(musa-au LANGUAGES C CXX OBJC OBJCXX)

set(CLAP_WRAPPER_DOWNLOAD_DEPENDENCIES TRUE)
include(FetchContent)
FetchContent_Declare(clap-wrapper
    GIT_REPOSITORY https://github.com/free-audio/clap-wrapper.git
    GIT_TAG c3a2531a5e66572b4246fc64271e2103d0de37bb)
FetchContent_MakeAvailable(clap-wrapper)

add_library(musa_au MODULE)
target_add_auv2_wrapper(
    TARGET musa_au
    OUTPUT_NAME "Harmony Musa"
    BUNDLE_IDENTIFIER "com.github.cmorillon.harmony-musa.au"
    BUNDLE_VERSION "${MUSA_VERSION}"
    MANUFACTURER_NAME "César"
    MANUFACTURER_CODE "CMor"
    SUBTYPE_CODE "musa"
    INSTRUMENT_TYPE "aufx"
    MACOS_EMBEDDED_CLAP_LOCATION "${MUSA_CLAP}")
