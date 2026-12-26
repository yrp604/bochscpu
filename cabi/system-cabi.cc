#include "bochs.h"
#include "pc_system.h"
#include "cpu/cpu.h"

bx_pc_system_c::bx_pc_system_c() {
    a20_mask =  BX_CONST64(0xffffffffffffffff);
    kill_bochs_request = 0;
    currCountdown = 1;
}

int bx_pc_system_c::register_timer(void *this_ptr, bx_timer_handler_t,
    Bit32u useconds, bool continuous, bool active, const char *id)
{
    assert(false);
    return 0;
}

int bx_pc_system_c::register_timer_ticks(void* this_ptr,
    bx_timer_handler_t funct, Bit64u ticks, bool continuous, bool active,
    const char *id)
{
    return 0; // timer id
}

void bx_pc_system_c::activate_timer_ticks(unsigned int index,
    Bit64u instructions, bool continuous)
{
    assert(false);
}

void bx_pc_system_c::deactivate_timer(unsigned int timer_index) { assert(false); }

int bx_pc_system_c::Reset(unsigned int) { assert(false); return 0; }

bool bx_pc_system_c::get_enable_a20(void) { assert(false); return true; }

void bx_pc_system_c::countdownEvent(void)
{
    bx_pc_system.currCountdown = 1;
}
#if BX_SUPPORT_MONITOR_MWAIT
// called by MONITOR so stores to the monitored page go through the checked
// physical access path, same as bochs' pc_system.cc
void bx_pc_system_c::TLB_disable_host_ptr(bx_phy_address paddr)
{
    for (unsigned i = 0; i < BX_SMP_PROCESSORS; i++)
        BX_CPU(i)->TLB_disable_host_ptr(PPFOf(paddr));
}
#endif

bx_pc_system_c bx_pc_system;
