# 0002 · Project PID namespace

Accepted. A short-lived CLI cannot retain Child handles. Use setsid and
unshare to start Berth as PID 1 in a new PID namespace. Keep only live
handles in the supervisor. Serve bounded local requests through a private
Unix socket. A startup pipe requires an acknowledgment. Losing the owner
causes the kernel to kill namespace residents. This avoids PID files and
daemon installation. It costs one supervisor and a waiting unshare process.
