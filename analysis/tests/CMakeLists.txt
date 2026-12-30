# Windows tests use mock data and a private pipe, never the installed service.
foreach(name IN ITEMS overload_diag fwdiag notch experimental_formats overload_stream kernels bulk_policy diag_ipc)
  add_executable(test_${name} test_${name}.cpp)
  target_link_libraries(test_${name} PRIVATE sdrplay_core)
  add_test(NAME ${name} COMMAND test_${name})
  set_tests_properties(${name} PROPERTIES TIMEOUT 60)
endforeach()

# Both architectures use the same test pipe on a Windows host.
set_tests_properties(diag_ipc PROPERTIES RUN_SERIAL TRUE)

# Run beside the DLL so the Windows loader uses the freshly built client.
add_executable(test_api_import test_api_import.cpp)
target_link_libraries(test_api_import PRIVATE sdrplay_api sdrplay_api_headers)
set_target_properties(test_api_import PROPERTIES RUNTIME_OUTPUT_DIRECTORY "${CMAKE_BINARY_DIR}")
add_test(NAME api_import COMMAND test_api_import)
