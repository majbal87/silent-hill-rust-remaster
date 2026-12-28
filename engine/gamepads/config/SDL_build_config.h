/* What of SDL 3 the game takes: its gamepads (XInput, DirectInput and its own drivers), and what they stand on. This file
   stands in for SDL's own of the same name: its settings for Windows, less every other part. */
#ifndef SILENT_HILL_SDL_BUILD_CONFIG_H
#define SILENT_HILL_SDL_BUILD_CONFIG_H

#include "build_config/SDL_build_config_windows.h"

#define SDL_AUDIO_DISABLED 1
#define SDL_CAMERA_DISABLED 1
#define SDL_DIALOG_DISABLED 1
#define SDL_GPU_DISABLED 1
#define SDL_HAPTIC_DISABLED 1
#define SDL_POWER_DISABLED 1
#define SDL_RENDER_DISABLED 1
#define SDL_SENSOR_DISABLED 1
#define SDL_TRAY_DISABLED 1
#define SDL_VIDEO_DISABLED 1

#undef SDL_AUDIO_DRIVER_WASAPI
#undef SDL_AUDIO_DRIVER_DSOUND
#undef SDL_AUDIO_DRIVER_DISK
#undef SDL_AUDIO_DRIVER_DUMMY
#undef SDL_CAMERA_DRIVER_MEDIAFOUNDATION
#undef SDL_CAMERA_DRIVER_DUMMY
#undef SDL_GPU_D3D11
#undef SDL_GPU_D3D12
#undef SDL_GPU_VULKAN
#undef SDL_HAPTIC_DINPUT
#undef SDL_POWER_WINDOWS
#undef SDL_SENSOR_WINDOWS
#undef SDL_SENSOR_DUMMY
#undef SDL_VIDEO_DRIVER_DUMMY
#undef SDL_VIDEO_DRIVER_OFFSCREEN
#undef SDL_VIDEO_DRIVER_WINDOWS
#undef SDL_VIDEO_OPENGL
#undef SDL_VIDEO_OPENGL_WGL
#undef SDL_VIDEO_OPENGL_ES2
#undef SDL_VIDEO_OPENGL_EGL
#undef SDL_VIDEO_RENDER_D3D
#undef SDL_VIDEO_RENDER_D3D11
#undef SDL_VIDEO_RENDER_D3D12
#undef SDL_VIDEO_RENDER_GPU
#undef SDL_VIDEO_RENDER_OGL
#undef SDL_VIDEO_RENDER_OGL_ES2
#undef SDL_VIDEO_RENDER_VULKAN
#undef SDL_VIDEO_VULKAN

/* Off in SDL too unless asked for: GameInput (it has lost controllers on some PCs), raw input and Windows.Gaming.Input. */
#undef SDL_JOYSTICK_GAMEINPUT
#undef SDL_JOYSTICK_RAWINPUT
#undef SDL_JOYSTICK_WGI

/* SDL's switch to another copy of itself at the start (its environment variable), out: the game runs what it carries. */
#define DYNAPI_NEEDS_DLOPEN 1

#endif
