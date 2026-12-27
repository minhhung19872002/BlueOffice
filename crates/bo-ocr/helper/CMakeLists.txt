cmake_minimum_required(VERSION 3.15)
project(blueocr CXX RC)
set(CMAKE_CXX_STANDARD 17)
set(CMAKE_CXX_STANDARD_REQUIRED ON)
find_package(Leptonica CONFIG REQUIRED)
find_package(Tesseract CONFIG REQUIRED)
# MODELS: folder with vie.traineddata and eng.traineddata, kept inside the program.
configure_file(models.rc.in models.rc @ONLY)
add_executable(blueocr main.cpp "${CMAKE_CURRENT_BINARY_DIR}/models.rc")
# Its package names no include folder.
target_include_directories(blueocr PRIVATE "${CMAKE_PREFIX_PATH}/include")
target_link_libraries(blueocr PRIVATE Tesseract::libtesseract)
# Control flow guard, address randomisation and no execution of data (the last two are defaults).
target_compile_options(blueocr PRIVATE /W4 /guard:cf)
target_link_options(blueocr PRIVATE /guard:cf /OPT:REF /OPT:ICF)
