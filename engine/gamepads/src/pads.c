/* SDL's gamepads under our own names, for lib.rs: each a call or two of SDL's, the names and types checked by SDL's own
   headers here. */
#define SDL_MAIN_HANDLED
#include <SDL3/SDL.h>
#include <SDL3/SDL_main.h>

/* What SDL is told before it starts: `ours`, its lists of devices left alone; never its driver for the DualSense (that
   controller has one writer, the game's own guarded reports); presses read whatever window is in front (the game itself
   keeps them to its own); Windows' timer as it is; no handlers of its own. It overrides what the PC's environment says
   (Steam sets some of SDL's there; the two lists come with what stood there). */
bool pads_start(const char *ignored, const char *ignored_hid)
{
    SDL_SetHintWithPriority(SDL_HINT_JOYSTICK_HIDAPI_PS5, "0", SDL_HINT_OVERRIDE);
    SDL_SetHintWithPriority(SDL_HINT_JOYSTICK_ALLOW_BACKGROUND_EVENTS, "1", SDL_HINT_OVERRIDE);
    SDL_SetHintWithPriority(SDL_HINT_TIMER_RESOLUTION, "0", SDL_HINT_OVERRIDE);
    SDL_SetHintWithPriority(SDL_HINT_NO_SIGNAL_HANDLERS, "1", SDL_HINT_OVERRIDE);
    SDL_SetHintWithPriority(SDL_HINT_GAMECONTROLLER_IGNORE_DEVICES, ignored, SDL_HINT_OVERRIDE);
    SDL_SetHintWithPriority(SDL_HINT_HIDAPI_IGNORE_DEVICES, ignored_hid, SDL_HINT_OVERRIDE);
    SDL_SetMainReady();
    if (!SDL_Init(SDL_INIT_GAMEPAD)) {
        return false;
    }
    /* (Each pad is asked; nothing waits in SDL's queue.) */
    SDL_SetGamepadEventsEnabled(false);
    SDL_SetJoystickEventsEnabled(false);
    return true;
}

void pads_end(void) { SDL_Quit(); }
const char *pads_why(void) { return SDL_GetError(); }

void pads_update(void)
{
    SDL_UpdateGamepads();
    SDL_FlushEvents(SDL_EVENT_FIRST, SDL_EVENT_LAST);
}

/* The pads there are, at most `most`; how many were written. */
int pads_list(Uint32 *ids, Uint16 *makers, Uint16 *products, int most)
{
    int n = 0, i;
    SDL_JoystickID *all = SDL_GetGamepads(&n);
    if (!all) {
        return 0;
    }
    n = SDL_min(n, most);
    for (i = 0; i < n; ++i) {
        ids[i] = all[i];
        makers[i] = SDL_GetGamepadVendorForID(all[i]);
        products[i] = SDL_GetGamepadProductForID(all[i]);
    }
    SDL_free(all);
    return n;
}

SDL_Gamepad *pad_open(Uint32 id) { return SDL_OpenGamepad(id); }
void pad_close(SDL_Gamepad *pad) { SDL_CloseGamepad(pad); }
bool pad_connected(SDL_Gamepad *pad) { return SDL_GamepadConnected(pad); }
const char *pad_name(SDL_Gamepad *pad) { return SDL_GetGamepadName(pad); }
Uint16 pad_maker(SDL_Gamepad *pad) { return SDL_GetGamepadVendor(pad); }
Uint16 pad_product(SDL_Gamepad *pad) { return SDL_GetGamepadProduct(pad); }
bool pad_button(SDL_Gamepad *pad, int button) { return SDL_GetGamepadButton(pad, (SDL_GamepadButton)button); }
Sint16 pad_axis(SDL_Gamepad *pad, int axis) { return SDL_GetGamepadAxis(pad, (SDL_GamepadAxis)axis); }
bool pad_rumble(SDL_Gamepad *pad, Uint16 low, Uint16 high, Uint32 ms) { return SDL_RumbleGamepad(pad, low, high, ms); }

#ifdef STAND_IN
/* A pad made of nothing, for checks on a PC without one. */
Uint32 stand_in_connect(Uint16 maker, Uint16 product, bool (SDLCALL *rumble)(void *, Uint16, Uint16))
{
    SDL_VirtualJoystickDesc d;
    SDL_INIT_INTERFACE(&d);
    d.type = SDL_JOYSTICK_TYPE_GAMEPAD;
    d.vendor_id = maker;
    d.product_id = product;
    d.naxes = SDL_GAMEPAD_AXIS_COUNT;
    d.nbuttons = SDL_GAMEPAD_BUTTON_TOUCHPAD + 1;
    d.button_mask = (1u << (SDL_GAMEPAD_BUTTON_TOUCHPAD + 1)) - 1;
    d.axis_mask = (1u << SDL_GAMEPAD_AXIS_COUNT) - 1;
    d.name = "A stand-in";
    d.Rumble = rumble;
    return SDL_AttachVirtualJoystick(&d);
}

void stand_in_disconnect(Uint32 id) { SDL_DetachVirtualJoystick(id); }
void stand_in_press(SDL_Gamepad *pad, int button, bool down) { SDL_SetJoystickVirtualButton(SDL_GetGamepadJoystick(pad), button, down); }
void stand_in_push(SDL_Gamepad *pad, int axis, Sint16 value) { SDL_SetJoystickVirtualAxis(SDL_GetGamepadJoystick(pad), axis, value); }
#endif
