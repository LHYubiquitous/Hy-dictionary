cmake_minimum_required(VERSION 3.22)
project(hy_ct2 LANGUAGES C CXX)

set(CMAKE_CXX_STANDARD 17)
set(CMAKE_CXX_STANDARD_REQUIRED ON)
set(CMAKE_POSITION_INDEPENDENT_CODE ON CACHE BOOL "" FORCE)
add_compile_options(-fPIC)

if(NOT DEFINED CT2_SOURCE_DIR)
  message(FATAL_ERROR "CT2_SOURCE_DIR must point to CTranslate2 source checkout")
endif()
if(NOT DEFINED SPM_SOURCE_DIR)
  message(FATAL_ERROR "SPM_SOURCE_DIR must point to SentencePiece source checkout")
endif()

# Build SentencePiece statically (Apache-2.0, zero external protobuf dependency)
set(SPM_ENABLE_SHARED OFF CACHE BOOL "" FORCE)
set(SPM_ENABLE_TCMALLOC OFF CACHE BOOL "" FORCE)
set(SPM_USE_BUILTIN_PROTOBUF ON CACHE BOOL "" FORCE)
set(SPM_BUILD_TEST OFF CACHE BOOL "" FORCE)
add_subdirectory("${SPM_SOURCE_DIR}" "${CMAKE_CURRENT_BINARY_DIR}/sentencepiece" EXCLUDE_FROM_ALL)

# Build CTranslate2 statically for Android arm64-v8a with Google Ruy ARM64 NEON backend (MIT + Apache-2.0)
set(BUILD_SHARED_LIBS OFF CACHE BOOL "" FORCE)
set(BUILD_CLI OFF CACHE BOOL "" FORCE)
set(BUILD_TESTS OFF CACHE BOOL "" FORCE)
set(WITH_MKL OFF CACHE BOOL "" FORCE)
set(WITH_DNNL OFF CACHE BOOL "" FORCE)
set(WITH_OPENBLAS OFF CACHE BOOL "" FORCE)
set(WITH_ACCELERATE OFF CACHE BOOL "" FORCE)
set(WITH_CUDA OFF CACHE BOOL "" FORCE)
set(WITH_CUDNN OFF CACHE BOOL "" FORCE)
set(WITH_TENSOR_PARALLEL OFF CACHE BOOL "" FORCE)
set(WITH_RUY ON CACHE BOOL "" FORCE)
set(OPENMP_RUNTIME "NONE" CACHE STRING "" FORCE)
set(ENABLE_CPU_DISPATCH OFF CACHE BOOL "" FORCE)
add_subdirectory("${CT2_SOURCE_DIR}" "${CMAKE_CURRENT_BINARY_DIR}/ctranslate2" EXCLUDE_FROM_ALL)

add_library(hy_ct2 SHARED hy_ct2_jni.cpp)

target_include_directories(hy_ct2 PRIVATE
  "${CT2_SOURCE_DIR}/include"
  "${SPM_SOURCE_DIR}/src"
)

target_link_libraries(hy_ct2 PRIVATE
  ctranslate2
  sentencepiece-static
  log
)
