/* Preloaded before libfaketime in the shifted PostgreSQL server (bin/clock.sh).
 *
 * libfaketime stops faking the clock while its own epoll_wait wrapper runs. PostgreSQL's timer signal arrives in
 * that wait, so the handler would read the real time, find that its deadline is a year away and set the timer
 * again: deadlock_timeout, statement_timeout and lock_timeout would never fire. The wait itself takes a relative
 * timeout and needs no faking.
 */
#define _GNU_SOURCE
#include <sys/epoll.h>
#include <sys/syscall.h>
#include <unistd.h>

int epoll_wait(int epfd, struct epoll_event *events, int maxevents, int timeout) {
  return (int)syscall(SYS_epoll_pwait, epfd, events, maxevents, timeout, NULL, 8);
}
