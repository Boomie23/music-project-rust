# Build the unmodified SendNote example in the pinned local DPF checkout.
cmake_minimum_required(VERSION 3.15...3.31)
project(InstrumentCheck LANGUAGES C CXX)
set(CMAKE_CXX_STANDARD 11)
set(DPF "${CMAKE_CURRENT_SOURCE_DIR}/../../../target/dpf-dev")
add_subdirectory("${DPF}" dpf)
set(EXAMPLE "${DPF}/examples/SendNote")
dpf_add_plugin(d_sendnote
    TARGETS clap vst3
    FILES_DSP "${EXAMPLE}/SendNoteExamplePlugin.cpp"
    FILES_UI "${EXAMPLE}/SendNoteExampleUI.cpp")
target_include_directories(d_sendnote PUBLIC "${EXAMPLE}")
