/* ARM64 Kernel Linker Script */

/* Kernel load address.
 * QEMU virt places the Linux FDT at RAM base (0x40000000). Keep the kernel
 * above that early-boot blob so x0 still points to intact device-tree data.
 */
KERNEL_BASE = 0x40200000;

ENTRY(_start)

SECTIONS
{
    . = KERNEL_BASE;

    .text : ALIGN(4K)
    {
        __text_start = .;
        *(.text.boot)
        *(.text .text.*)
        /* Ensure secondary_entry is in text section */
        KEEP(*(.text.secondary_entry))
        . = ALIGN(4K);
        __text_end = .;
    }
    
    .rodata : ALIGN(4K)
    {
        __rodata_start = .;
        *(.rodata .rodata.*)
        . = ALIGN(4K);
        __rodata_end = .;
    }
    
    .data : ALIGN(4K)
    {
        __data_start = .;
        *(.data .data.*)
        . = ALIGN(4K);
    }
    
    .bss : ALIGN(4K)
    {
        __bss_start = .;
        *(.bss .bss.*)
        *(COMMON)
        . = ALIGN(16);
        __bss_end = .;
    }

    __kernel_image_end = .;
    

    .heap (NOLOAD) : ALIGN(4K)
    {
        __heap_start = .;
        . += 0x10000000; /* KERNEL_HEAP_SIZE in src/main_logic.rs */
        __heap_end = .;
        . = ALIGN(4K);
    }

    .stack (NOLOAD) : ALIGN(16)
    {
        __stack_bottom = .;
        __boot_stack_base = .;
        . += 0x80000; /* 512KB stack */
        __stack_top = .;
    }
    
    /DISCARD/ :
    {
        *(.comment)
        *(.gnu*)
        *(.note*)
        *(.eh_frame*)
    }
    
    __kernel_end = .;
}
