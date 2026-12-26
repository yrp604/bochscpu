#include "bochs.h"
#include "cpu/cpu.h"
#include "memory/memory-bochs.h"
#include "cpu/icache.h"

namespace rust {
extern "C" {
    Bit8u* mem_guest_to_host(unsigned, bx_phy_address, unsigned);
    void mem_read_phy(unsigned, bx_phy_address, unsigned, void *);
    void mem_write_phy(unsigned, bx_phy_address, unsigned, void *);
}
}

extern "C" {
// The host page backing gpa was replaced or removed. Bochs caches host
// pointers into guest memory (TLBs, prefetch queue, stack cache) and decoded
// instructions (trace and instruction caches), so drop anything that could
// still refer to it. With flush_tlb false the caller flushes the TLBs later,
// once for a batch of pages. The decoded instruction caches can't be batched,
// bochs never flushes its physically indexed icache and relies on the per page
// write stamps instead.
void mem_page_changed(bx_phy_address gpa, bool flush_tlb) {
    for (unsigned i = 0; i < BX_SMP_PROCESSORS; i++) {
        BX_CPU_C *c = BX_CPU(i);
        // traceCache is allocated by initialize(), before that nothing is
        // cached, and handleSMC() would dereference it
        if (c == NULL || c->traceCache == NULL)
            return;
    }

    if (flush_tlb) {
        for (unsigned i = 0; i < BX_SMP_PROCESSORS; i++)
            BX_CPU(i)->TLB_flush();
    }

    pageWriteStampTable.decWriteStamp(gpa);
}
}

BX_MEM_C::BX_MEM_C() = default;
BX_MEM_C::~BX_MEM_C() = default;
BX_MEMORY_STUB_C::BX_MEMORY_STUB_C() = default;
BX_MEMORY_STUB_C::~BX_MEMORY_STUB_C() = default;

void BX_MEM_C::writePhysicalPage(BX_CPU_C *cpu, bx_phy_address addr,
                                                                      unsigned len, void *data)
{
    return rust::mem_write_phy(cpu->which_cpu(), addr, len, data);
}

void BX_MEM_C::readPhysicalPage(BX_CPU_C *cpu, bx_phy_address addr, unsigned len, void *data)
{
    return rust::mem_read_phy(cpu->which_cpu(), addr, len, data);
}

Bit8u *BX_MEM_C::getHostMemAddr(BX_CPU_C *cpu, bx_phy_address addr, unsigned rw)
{
    return rust::mem_guest_to_host(cpu->which_cpu(), addr, rw);
}

bool BX_MEM_C::dbg_fetch_mem(BX_CPU_C *cpu, bx_phy_address addr, unsigned len, Bit8u *buf)
{
    assert(false);

    return false;
}


bool BX_MEM_C::registerMemoryHandlers(
    void *param,
    memory_handler_t read_handler,
    memory_handler_t write_handler,
    memory_direct_access_handler_t da_handler,
    bx_phy_address begin_addr,
    bx_phy_address end_addr)
{
    assert(false);

    return false;
}

Bit64u BX_MEMORY_STUB_C::get_memory_len()
{
    return (BX_MEM_THIS len);
}

BX_MEM_C bx_mem;
