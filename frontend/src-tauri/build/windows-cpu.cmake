# whisper.cpp links ggml into the desktop executable. MSVC may reuse its
# C++ template instantiations in ONNX Runtime even when Whisper is idle.
if(WIN32 AND PROJECT_NAME STREQUAL "whisper.cpp")
    # GGML_NATIVE=OFF alone enables AVX and AVX2 by default. Use the x64
    # compiler baseline for portable builds and leave Vulkan enabled.
    foreach(feature NATIVE AVX AVX2 AVX512 AVX512_VBMI AVX512_VNNI AVX512_BF16 FMA F16C AMX_TILE AMX_INT8 AMX_BF16)
        set(GGML_${feature} OFF CACHE BOOL "Portable Windows CPU baseline" FORCE)
    endforeach()
endif()
