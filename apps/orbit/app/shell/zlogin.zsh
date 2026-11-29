# Orbit: load your .zlogin, then hand ZDOTDIR back.
if [[ -r "$ORBIT_USER_ZDOTDIR/.zlogin" ]]; then
  ZDOTDIR="$ORBIT_USER_ZDOTDIR"
  source "$ORBIT_USER_ZDOTDIR/.zlogin"
fi
if [[ -n "$_orbit_had_zdotdir" ]]; then ZDOTDIR="$ORBIT_USER_ZDOTDIR"; else unset ZDOTDIR; fi
