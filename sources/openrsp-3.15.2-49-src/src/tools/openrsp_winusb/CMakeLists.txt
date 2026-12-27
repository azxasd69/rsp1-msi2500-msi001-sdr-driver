# openrsp_winusb: installs/removes OpenRSP's WinUSB driver package on Windows
# (its INF is openrsp_winusb.inf, installed next to it).
# Plain C on Win32 APIs only (crypt32, wintrust, setupapi, advapi32; mssign32 loaded at run
# time). Shipped from the i686 build, like the service.
add_executable(openrsp_winusb openrsp_winusb.c)
# Next to sdrplay_apiService.exe at the top of the build tree, where stage.sh takes it from.
set_target_properties(openrsp_winusb PROPERTIES RUNTIME_OUTPUT_DIRECTORY ${CMAKE_BINARY_DIR})
target_compile_definitions(openrsp_winusb PRIVATE UNICODE _UNICODE _WIN32_WINNT=0x0A00 WINVER=0x0A00)
target_link_libraries(openrsp_winusb PRIVATE crypt32 wintrust setupapi advapi32)
if(MSVC)
  target_compile_features(openrsp_winusb PRIVATE c_std_11)
  target_link_options(openrsp_winusb PRIVATE /DYNAMICBASE /NXCOMPAT /TSAWARE)
  return()
endif()
target_compile_options(openrsp_winusb PRIVATE -municode -Wall -Wextra -Wpedantic)
# wmain (-municode); console subsystem 6.0, ASLR, DEP, terminal-server aware, as the service.
target_link_options(openrsp_winusb PRIVATE -municode -static -static-libgcc
  "LINKER:--dynamicbase" "LINKER:--nxcompat" "LINKER:--tsaware"
  "LINKER:--major-subsystem-version=6" "LINKER:--minor-subsystem-version=0")
