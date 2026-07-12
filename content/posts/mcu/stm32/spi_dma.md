---
title:       STM32 SPI DMA 踩坑记录
date:        2026-05-20
category:    MCU
summary:     分析 DMA 配置错误导致 SPI 异常的问题，总结外设时钟、突发模式和 FIFO 阈值的耦合关系。
tags:        [STM32, SPI, DMA, W25Q64]
author:      ysd
---

# STM32 SPI DMA 踩坑记录

## 背景

调试 W25Q64 外挂 Flash 时，SPI 中断模式正常但 DMA 模式一直 receipt timeout。

## 根因

1. 未使能 DMA 所在总线时钟（RCC_AHBENR）
2. DMA channel 未与 SPI peripheral 匹配
3. MemBurst / FifoThreshold 配置冲突

## 解决方案

在 `spi_init()` 之前先调用 `__HAL_RCC_DMA1_CLK_ENABLE()`。

## 参考

- STM32F4xx Reference Manual RM0090
- AN4031 Application Note
