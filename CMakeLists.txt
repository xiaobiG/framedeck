cmake_minimum_required(VERSION 3.24)
project(FrameDeck VERSION 0.6.0 LANGUAGES CXX)
# Some MSVC/CMake combinations read UTF-8 /showIncludes as GBK. With an
# incorrect prefix Ninja silently reuses stale objects after header changes.
if(MSVC AND CMAKE_CL_SHOWINCLUDES_PREFIX MATCHES "^娉ㄦ剰:")
    set(CMAKE_CL_SHOWINCLUDES_PREFIX "注意: 包含文件:  ")
endif()
set(CMAKE_CXX_STANDARD 20)
set(CMAKE_CXX_STANDARD_REQUIRED ON)

find_package(Qt6 6.5 REQUIRED COMPONENTS Quick QuickControls2)
find_package(MpvQt 1.2 REQUIRED)
qt_standard_project_setup(REQUIRES 6.5)

include(FetchContent)
FetchContent_Declare(CxxQt
    GIT_REPOSITORY https://github.com/KDAB/cxx-qt-cmake.git
    GIT_TAG 06a121ef560a0b368008ca3de35fb185fe91de21)
FetchContent_MakeAvailable(CxxQt)
cxx_qt_import_crate(
    MANIFEST_PATH Cargo.toml
    CRATES framedeck_bridge
    LOCKED
    QT_MODULES Qt::Core
)

qt_add_executable(FrameDeck WIN32 app/main.cpp app/decode.cpp app/frame.cpp app/player.cpp app/player.h)
target_compile_definitions(FrameDeck PRIVATE FRAMEDECK_VERSION="${PROJECT_VERSION}")
target_compile_definitions(FrameDeck PRIVATE $<$<CONFIG:Release>:QT_NO_MESSAGELOGCONTEXT>)
if(WIN32)
    configure_file(app/version.rc.in version.rc @ONLY)
    set_source_files_properties("${CMAKE_CURRENT_BINARY_DIR}/version.rc" PROPERTIES OBJECT_DEPENDS "${CMAKE_CURRENT_BINARY_DIR}/FrameDeck.ico")
    target_sources(FrameDeck PRIVATE "${CMAKE_CURRENT_BINARY_DIR}/version.rc")
endif()
# The repository-local SDK contains unrelated QML examples. The staging
# script scans only app/ when collecting the shared Qt runtime.
set_property(TARGET FrameDeck PROPERTY QT_QML_MODULE_NO_IMPORT_SCAN ON)
qt_add_resources(FrameDeck "ui" PREFIX "/" BASE "app" FILES
    app/Main.qml app/ControlZones.qml app/Preferences.qml app/PlaybackControls.qml app/DeckButton.qml app/Glyph.qml app/Playlist.qml app/Session.qml app/Tasks.qml)
target_link_libraries(FrameDeck PRIVATE
    Qt6::Quick Qt6::QuickControls2 MpvQt::MpvQt framedeck_bridge)
if(MSVC)
    target_compile_options(FrameDeck PRIVATE /utf-8 /permissive-)
endif()

option(FRAMEDECK_SMOKE "Build the interactive test driver" OFF)
if(FRAMEDECK_SMOKE)
    find_package(Qt6 REQUIRED COMPONENTS Test)
    target_sources(FrameDeck PRIVATE tests/smoke.cpp tests/library.cpp)
    target_compile_definitions(FrameDeck PRIVATE FRAMEDECK_SMOKE)
    target_link_libraries(FrameDeck PRIVATE Qt6::Test)
endif()
