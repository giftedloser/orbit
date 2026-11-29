# Orbit: load your .zprofile.
if [[ -r "$ORBIT_USER_ZDOTDIR/.zprofile" ]]; then
  ZDOTDIR="$ORBIT_USER_ZDOTDIR"
  source "$ORBIT_USER_ZDOTDIR/.zprofile"
  ZDOTDIR="$_orbit_ours"
fi
